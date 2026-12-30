//! What a world save holds besides the terrain: the entities, where you were and how
//! the creatures stood. It is the last part of the save (`edits::save`), opaque to the
//! terrain.

use super::items::{satchel_of, Lying};
use super::lights::Ideal;
use super::spells::SavedSpells;
use super::survival::growths::Spot;
use super::survival::homes::{Region, Tenant};
use super::survival::wand::{Bridge, Spell, Wand};
use super::survival::web::{self, Knot, Placed, WandKind, Web, KINDS as WANDS};
use super::survival::{goods, Station, StationKind, Survival};
use super::*;
use h3_engine::save::{self, read_position, write_position, Reader, SavedState};
use h3_game::container::{Container, Containers};
use h3_game::items::{Kinds, Stack};
use h3_space::frame::EDGE;
use h3_space::h2::MOST_RINGS;
use h3_space::local::LocalFrame;

/// The version of this part. Bump it per change and keep reading the older ones.
/// 2: where the sun is. 3: where home is, dead or alive, and which spiders are wild.
/// 4: creatures of several parts. 5: what you gathered. 6: that comes first, so damage to
/// the rest doesn't cost it. 7: instead of that, what holds items and what lies on the
/// ground; at the end, what creatures have in mind. 8: digging spells, after the items.
/// 9 had the first sketch of the living tree. 10: the living tree (see `write_survival`).
/// 11: numbered stacks and the hotbar.
/// 12: directed webs and the duration and range of placed lights.
/// 13: whether the first splinter wand has been found.
/// 14 separates Construct from adhesion, replaces Gravity with Float and stores plans.
const VERSION: u32 = 14;
const SANDBOX_VERSION: u32 = 8;
/// No creature has more parts than this.
const MAX_PARTS: u32 = 64;

/// The parts of a save that aren't terrain, read and checked but not yet in use.
pub(super) struct Living {
    survival: Option<Tree>,
    state: SavedState,
    camera: Entity,
    /// None if you were dead: you come back at home.
    you: Option<(Entity, Player)>,
    /// The parts of their bodies.
    creatures: Vec<(Entity, Vec<Frame>)>,
    sun: Option<Ideal>,
    /// None in an older save made while you were dead.
    home: Option<(Cell, V4)>,
    wild: Vec<Entity>,
    /// What creatures have in mind, as their scripts wrote it.
    memories: Vec<(Entity, Vec<u8>)>,
}

/// What a damaged save still gives you, as long as it was read before the damage.
#[derive(Default)]
pub(super) struct Kept {
    pub containers: Containers,
    /// What lay on the ground, with the handles it had.
    pub lying: Vec<(Entity, Lying)>,
    /// None from before there were digging spells.
    pub spells: Option<SavedSpells>,
}

fn write_frame(out: &mut Vec<u8>, f: &Frame) {
    for x in [f.cell.i, f.cell.j, f.cell.k] {
        out.extend_from_slice(&x.to_le_bytes());
    }
    for x in f.m.0 {
        out.extend_from_slice(&x.to_le_bytes());
    }
}

/// Whether a saved place can be somewhere. A little past the edge is fine: a creature
/// that was near you there may have walked on.
fn known(at: &Position) -> bool {
    at.from_start() < EDGE + 2.0 * ACTIVE_RADIUS
}

fn read_frame(r: &mut Reader<'_>) -> Result<Frame, save::LoadError> {
    let cell = Cell::new(r.i64()?, r.i64()?, r.i64()?);
    let mut m = M4::IDENTITY;
    for x in &mut m.0 {
        *x = r.f64()?;
    }
    // columns: three unit axes and a point, all square to each other
    for i in 0..4 {
        for j in 0..4 {
            let want = [1.0, 1.0, 1.0, -1.0][i] * (i == j) as u8 as f64;
            let got = mdot(&m.col(i), &m.col(j));
            if got.is_nan() || (got - want).abs() > 1e-6 {
                return Err(save::LoadError::Corrupt);
            }
        }
    }
    let f = Frame { cell, m };
    if m.col(3)[3] <= 0.0 || !known(&f.pos()) {
        return Err(save::LoadError::Corrupt);
    }
    Ok(f)
}

/// A number that isn't absurd.
fn sane(x: f64, most: f64) -> Result<f64, save::LoadError> {
    if x.abs() <= most {
        Ok(x)
    } else {
        Err(save::LoadError::Corrupt)
    }
}

impl World {
    pub(super) fn save_living(&self) -> Vec<u8> {
        let version = if self.survival.is_some() {
            VERSION
        } else {
            SANDBOX_VERSION
        };
        let mut out = version.to_le_bytes().to_vec();
        self.write_items(&mut out);
        self.write_spells(&mut out);
        let state = save::save(&SavedState::of(
            self.engine.clock.tick(),
            &self.engine.store,
        ));
        out.extend_from_slice(&(state.len() as u32).to_le_bytes());
        out.extend_from_slice(&state);
        out.extend_from_slice(&self.engine.camera.0.to_le_bytes());
        out.push(!self.is_dead() as u8);
        if !self.is_dead() {
            let p = &self.player;
            out.extend_from_slice(&self.engine.body.0.to_le_bytes());
            write_frame(&mut out, &self.body_at());
            write_position(&mut out, &Position::new(p.home.0, p.home.1));
            out.push((p.mode == Mode::Fly) as u8);
            let v = [p.pitch, p.fuel, p.fly_speed];
            for x in v.iter().chain(&p.vel).chain(&p.fly_vel) {
                out.extend_from_slice(&x.to_le_bytes());
            }
        }
        // one that was just killed is still among them, but no longer in the store
        let alive = |e: Entity| self.engine.store.alive(e);
        let creatures: Vec<_> = self.creatures.places().filter(|c| alive(c.0)).collect();
        out.extend_from_slice(&(creatures.len() as u32).to_le_bytes());
        for (e, body) in creatures {
            out.extend_from_slice(&e.0.to_le_bytes());
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            for f in body {
                write_frame(&mut out, &f);
            }
        }
        out.push(self.lights.sun.is_some() as u8);
        if let Some(s) = self.lights.sun {
            for x in [s.cell.i, s.cell.j, s.cell.k] {
                out.extend_from_slice(&x.to_le_bytes());
            }
            for x in s.at {
                out.extend_from_slice(&x.to_le_bytes());
            }
        }
        write_position(
            &mut out,
            &Position::new(self.player.home.0, self.player.home.1),
        );
        let wild = &self.fights.wild;
        let store = &self.engine.store;
        let wild: Vec<Entity> = wild.iter().copied().filter(|&e| store.alive(e)).collect();
        out.extend_from_slice(&(wild.len() as u32).to_le_bytes());
        for e in wild {
            out.extend_from_slice(&e.0.to_le_bytes());
        }
        let mut minded = vec![];
        store.each(&mut |e| minded.extend(store.kind(e).map(|k| (e, k))));
        let memories = self.minds.memories(minded.into_iter());
        out.extend_from_slice(&(memories.len() as u32).to_le_bytes());
        for (e, m) in memories {
            out.extend_from_slice(&e.0.to_le_bytes());
            out.extend_from_slice(&(m.len() as u32).to_le_bytes());
            out.extend_from_slice(&m);
        }
        if let Some(tree) = &self.survival {
            self.write_survival(&mut out, tree);
        }
        out
    }

    fn write_spells(&self, out: &mut Vec<u8>) {
        let s = self.spells_to_save();
        out.push(s.free as u8);
        write_name(out, &s.chosen);
        out.extend_from_slice(&(s.known.len() as u32).to_le_bytes());
        for id in &s.known {
            write_name(out, id);
        }
    }

    pub(super) fn write_items(&self, out: &mut Vec<u8>) {
        let (kinds, all) = (&self.items.kinds, &self.items.containers);
        let numbered = self.survival.is_some();
        out.extend_from_slice(&(all.iter().count() as u32).to_le_bytes());
        for (id, c) in all.iter() {
            let slots = c.slots().iter().enumerate();
            let full: Vec<_> = slots.filter_map(|(i, s)| Some((i, (*s)?))).collect();
            for x in [id, c.rings() as u32, full.len() as u32] {
                out.extend_from_slice(&x.to_le_bytes());
            }
            for (slot, s) in full {
                out.extend_from_slice(&(slot as u32).to_le_bytes());
                write_stack(out, kinds, &s, numbered);
            }
        }
        let lying = self.items.by_age();
        out.extend_from_slice(&(lying.len() as u32).to_le_bytes());
        for (e, l) in lying {
            out.extend_from_slice(&e.0.to_le_bytes());
            write_stack(out, kinds, &l.stack, numbered);
            out.push(l.still as u8 | (l.thrown as u8) << 1);
            write_frame(out, &l.frame.anchor);
        }
    }

    /// Put what `read_living` found into the world. The terrain is in place already.
    pub(super) fn take_living(&mut self, l: Living) {
        self.in_tree = l.survival.is_some();
        self.camera.shoulder = self.in_tree;
        self.moved = Default::default();
        self.survival = None;
        self.bridges.clear();
        if let Some(tree) = l.survival {
            self.live_here();
            self.survival = Some(tree.survival);
            self.bridges = tree.bridges;
        }
        self.place_bridges();
        self.engine = Engine {
            clock: Clock::at(l.state.tick),
            now: l.state.tick,
            store: l.state.restore(),
            camera: l.camera,
            ..Default::default()
        };
        let mut all = vec![];
        let store = &self.engine.store;
        store.each(&mut |e| all.extend(store.pos(e).map(|p| (e, p))));
        for (e, at) in all {
            self.engine.spatial.insert(e, at);
        }
        self.engine.store.set_active(self.engine.camera, true);
        self.lights.sun = l.sun;
        self.fights = fights::Fights::at(l.state.tick);
        self.fights.wild = l.wild.into_iter().collect();
        let r_m = self.params.r_meters;
        self.creatures
            .set_down(l.creatures.into_iter().map(|(e, body)| {
                let parts = body.into_iter().map(|f| LocalFrame::new(f, r_m));
                (e, parts.collect())
            }));
        self.refresh_scripts();
        for (e, m) in l.memories {
            if let Some(kind) = self.engine.store.kind(e) {
                self.minds.remind(e, kind, &m);
            }
        }
        if let Some((body, _)) = l.you {
            self.engine.body = body;
        }
        let Some((_, player)) = l.you else {
            self.start_over();
            if let Some(home) = l.home {
                self.player.home = home;
                self.come_back();
            }
            return;
        };
        let body = self.engine.body;
        self.engine.store.set_active(body, true);
        self.player = player;
        self.life = Life::Alive;
        self.body_jumped();
        if !matches!(self.camera.mode, CamMode::Spectator { .. }) {
            self.camera.snap(&self.player, r_m, self.third_person);
        }
        self.send_pos();
    }
}

/// Where you must have been, for a save that doesn't say: at the start, at home, where you
/// are, and wherever you dug or left something.
pub(super) fn places_of(l: &edits::Loaded, living: Option<&Living>) -> Places {
    let mut been = Places::default();
    been.guessed = true;
    let mut visit = |at: Position| been.visit(at, l.gen_version);
    visit(crate::tree::anchor(l.seed, spawn_slot()));
    if let Some(living) = living {
        let homes = living.home.iter();
        let homes = homes.chain(living.you.iter().map(|y| &y.1.home));
        homes.for_each(|(cell, p)| visit(Position::new(*cell, *p)));
        living.state.entities.iter().for_each(|e| visit(e.pos));
    }
    visit_works(&mut been, l.gen_version, &l.edits, &l.lamps);
    been
}

/// Wherever you dug, filled in or put a lamp, you have been.
pub(super) fn visit_works(been: &mut Places, version: i64, edits: &EditLayer, lamps: &[Lamp]) {
    for x in lamps {
        been.visit(Position::new(x.cell, x.pos), version);
    }
    for o in &edits.ops {
        been.visit(Position::new(o.cell, o.center), version);
    }
}

/// Why this part can't be used.
pub(super) enum Unread {
    /// Written by a newer version of the game.
    Newer(u32),
    /// What you carried may still be readable.
    Damaged(Kept),
}

/// Read and check. Nobody was anywhere in a save from before there was such a part.
pub(super) fn read_living(bytes: &[u8]) -> Result<(Option<Living>, Kept), Unread> {
    let mut kept = Kept::default();
    if bytes.is_empty() {
        return Ok((None, kept));
    }
    match read(bytes, &mut kept) {
        Ok(living) => Ok((Some(living), kept)),
        Err(save::LoadError::UnknownVersion(v)) if v > VERSION => Err(Unread::Newer(v)),
        Err(_) => Err(Unread::Damaged(kept)),
    }
}

fn write_name(out: &mut Vec<u8>, name: &str) {
    out.push(name.len() as u8);
    out.extend_from_slice(name.as_bytes());
}

fn read_name(r: &mut Reader<'_>) -> Result<String, save::LoadError> {
    let len = r.take(1)?[0] as usize;
    Ok(String::from_utf8_lossy(r.take(len)?).into_owned())
}

fn read_spells(r: &mut Reader<'_>) -> Result<SavedSpells, save::LoadError> {
    let free = r.take(1)?[0] != 0;
    let chosen = read_name(r)?;
    let mut known = vec![];
    for _ in 0..r.u32()? {
        known.push(read_name(r)?);
    }
    Ok(SavedSpells {
        free,
        known,
        chosen,
    })
}

/// Kinds are saved by name: their numbers may change.
fn write_stack(out: &mut Vec<u8>, kinds: &Kinds, s: &Stack, numbered: bool) {
    write_name(out, &kinds.get(s.kind).id);
    out.extend_from_slice(&s.n.to_le_bytes());
    if numbered {
        out.extend_from_slice(&s.own.to_le_bytes());
    }
}

/// None if there no longer is such a kind.
fn graft_name(id: &str, version: u32) -> &str {
    match (version, id) {
        (..=13, "graft_gravity") => "graft_float",
        (..=13, "graft_bind") => "graft_construct",
        _ => id,
    }
}

fn read_stack(
    r: &mut Reader<'_>,
    kinds: &Kinds,
    version: u32,
) -> Result<Option<Stack>, save::LoadError> {
    let kind = kinds.by_id(graft_name(&read_name(r)?, version));
    let n = r.u64()?;
    if n == 0 {
        return Err(save::LoadError::Corrupt);
    }
    let own = if version >= 11 { r.u32()? } else { 0 };
    Ok(kind.map(|kind| Stack { kind, n, own }))
}

/// What holds items goes into `kept` container by container, then what lay on the ground
/// piece by piece: whatever was read before the damage is still yours.
fn read_items(r: &mut Reader<'_>, kept: &mut Kept, version: u32) -> Result<(), save::LoadError> {
    let there = |ok: bool| ok.then_some(()).ok_or(save::LoadError::Corrupt);
    let kinds = items::kinds();
    for _ in 0..r.u32()? {
        let (id, rings) = (r.u32()?, r.u32()? as usize);
        there(rings <= MOST_RINGS)?;
        let mut c = if version >= 11 && id == items::HOTBAR {
            Container::row(items::PLACES)
        } else {
            Container::new(rings)
        };
        for _ in 0..r.u32()? {
            let slot = r.u32()? as usize;
            if let Some(s) = read_stack(r, &kinds, version)? {
                there(c.put(slot, s))?;
            }
        }
        kept.containers.insert(id, c);
    }
    for _ in 0..r.u32()? {
        let e = Entity(r.u64()?);
        let stack = read_stack(r, &kinds, version)?;
        let flags = r.take(1)?[0];
        let frame = read_frame(r)?;
        if let Some(stack) = stack {
            // the world sets its scale
            let mut l = Lying::new(stack, LocalFrame::new(frame, 1.0));
            (l.still, l.thrown) = (flags & 1 != 0, flags & 2 != 0);
            kept.lying.push((e, l));
        }
    }
    Ok(())
}

fn read_gathered(r: &mut Reader<'_>) -> Result<Tally, save::LoadError> {
    let mut gathered = Tally::default();
    for _ in 0..r.u32()? {
        let n = r.take(1)?[0] as usize;
        let id = materials::by_id(&String::from_utf8_lossy(r.take(n)?));
        let cm3 = r.u64()?;
        // one there no longer is can't be carried
        if let Some(id) = id {
            gathered[id] = cm3;
        }
    }
    Ok(gathered)
}

/// What a save knows of a living tree.
struct Tree {
    survival: Survival,
    bridges: Vec<Bridge>,
}

impl World {
    /// Spells, stations and food by name, everything else by number.
    fn write_survival(&self, out: &mut Vec<u8>, s: &Survival) {
        let count = |out: &mut Vec<u8>, n: usize| out.extend_from_slice(&(n as u32).to_le_bytes());

        out.push(s.selected.unwrap_or(u8::MAX));
        out.push(u8::from(s.found_splinter_wand));
        count(out, s.wands.len());
        for (own, wand) in &s.wands {
            out.extend_from_slice(&own.to_le_bytes());
            out.extend_from_slice(&wand.mana.to_le_bytes());
            count(out, wand.web.cells.iter().flatten().count());
            for (i, p) in wand.web.cells.iter().enumerate() {
                if let Some(p) = p {
                    out.extend_from_slice(&[i as u8, p.side]);
                    write_name(out, p.knot.id());
                }
            }
        }
        count(out, s.woke.iter().count());
        if let Some(f) = &s.woke {
            write_frame(out, f);
        }
        count(out, s.stations.len());
        for x in &s.stations {
            write_name(out, x.kind.name());
            write_frame(out, &x.frame);
        }
        count(out, self.bridges.len());
        for b in &self.bridges {
            write_position(out, &b.from);
            write_position(out, &b.to);
        }
        count(out, s.magic.plans.len());
        for b in &s.magic.plans {
            write_position(out, &b.from);
            write_position(out, &b.to);
        }
        count(out, s.lit.len());
        for l in &s.lit {
            write_position(out, &l.at);
            out.extend_from_slice(&l.until.to_le_bytes());
            out.extend_from_slice(&l.lasts.to_le_bytes());
            out.extend_from_slice(&l.range.to_le_bytes());
        }
        count(out, s.growths.cut.len());
        for ((spot, index), back) in &s.growths.cut {
            out.extend_from_slice(&spot.chain.to_le_bytes());
            out.extend_from_slice(&spot.ring.to_le_bytes());
            out.extend_from_slice(&spot.side.to_le_bytes());
            out.push(*index);
            out.extend_from_slice(&back.to_le_bytes());
        }
        // one that was killed since the last tick is not at home any more
        let home = s.homes.iter().map(|(r, t)| (r, t.saved(&self.engine)));
        let home: Vec<_> = home.collect();
        count(out, home.len());
        for (r, t) in home {
            out.extend_from_slice(&r.chain.to_le_bytes());
            out.extend_from_slice(&r.along.to_le_bytes());
            out.extend_from_slice(&r.side.to_le_bytes());
            out.push(t.out.is_some() as u8);
            out.extend_from_slice(&t.out.map_or(0, |e| e.0).to_le_bytes());
            out.extend_from_slice(&t.back.to_le_bytes());
        }
    }
}

/// Restrictions of versions 10 and 11 only.
pub(super) fn legacy_spell(spell: Spell, i: usize) -> bool {
    let steady = matches!(spell, Spell::Light | Spell::Perception);
    match i {
        2 => steady,
        3 => !matches!(spell, Spell::Bolt | Spell::Perception | Spell::Sail),
        _ => !steady,
    }
}

fn read_survival(
    r: &mut Reader<'_>,
    version: u32,
    containers: &mut Containers,
    lying: &[(Entity, Lying)],
    is_creature: impl Fn(Entity) -> bool,
) -> Result<Tree, save::LoadError> {
    use save::LoadError::Corrupt;
    let there = |ok: bool| ok.then_some(()).ok_or(Corrupt);
    let int = |r: &mut Reader<'_>| Ok::<i32, save::LoadError>(r.u32()? as i32);
    let place = |r: &mut Reader<'_>| {
        let at = read_position(r)?;
        let on = (mdot(&at.p, &at.p) + 1.0).abs() < 1e-3 * at.p[3] * at.p[3];
        (on && known(&at)).then_some(at).ok_or(Corrupt)
    };
    let mut s = Survival::default();
    let kinds = items::kinds();
    let of_item = |item: &Stack| WANDS.iter().find(|k| kinds.get(item.kind).id == k.id);
    let wands: std::collections::BTreeMap<_, _> = containers
        .iter()
        .flat_map(|(_, c)| c.slots().iter().flatten())
        .chain(lying.iter().map(|(_, l)| &l.stack))
        .filter_map(|x| Some((x.own, of_item(x)?)))
        .collect();
    let twig = &WANDS[0];
    let ash = web::kind("ash_wand").unwrap();
    let mut read_wand =
        |r: &mut Reader<'_>, mana: f64, of: &WandKind| -> Result<Wand, save::LoadError> {
            there((0.0..=1000.0).contains(&mana))?;
            let mut wand = Wand::new(mana);
            if version < 12 {
                let mut sockets = [None; 4];
                for (i, x) in sockets.iter_mut().enumerate() {
                    *x = Spell::of_graft(graft_name(&read_name(r)?, version))
                        .filter(|s| legacy_spell(*s, i));
                }
                let (mut web, extra) = Web::of_sockets(of.id == ash.id, sockets);
                if let Some(spell) = extra {
                    let kind = kinds.by_id(spell.about().graft).unwrap();
                    if !containers
                        .get_mut(items::SATCHEL)
                        .is_some_and(|c| c.add(&kinds, kind, 1) == 0)
                    {
                        web.cells[7] = Some(Placed {
                            knot: Knot::Spell(spell),
                            side: 3,
                        });
                    }
                }
                wand.web = web;
            } else {
                // Seed only the fixed cast types, including any missing from the file.
                wand.web = Web::of_kind(of);
                for cell in &mut wand.web.cells {
                    if cell.is_some_and(|p| !matches!(p.knot, Knot::Cast(_))) {
                        *cell = None
                    }
                }
                for _ in 0..r.u32()? {
                    let i = r.take(1)?[0] as u16;
                    let side = r.take(1)?[0];
                    let id = read_name(r)?;
                    if side > 6 || !of.open.contains(&i) {
                        continue;
                    }
                    let cell = &mut wand.web.cells[i as usize];
                    let knot = match *cell {
                        Some(p) if matches!(p.knot, Knot::Cast(_)) => {
                            (p.knot.id() == id).then_some(p.knot)
                        }
                        _ if id == "empty" => Some(Knot::Empty),
                        _ => Knot::of_graft(graft_name(&id, version)),
                    };
                    if let Some(knot) = knot {
                        *cell = Some(Placed { knot, side })
                    }
                }
            }
            Ok(wand)
        };
    if version == 10 {
        let mana = r.f64()?;
        let flags = r.take(1)?[0];
        s.wands.insert(
            1,
            read_wand(r, mana, if flags & 2 != 0 { ash } else { twig })?,
        );
        let kinds = items::kinds();
        let kind = kinds
            .by_id(if flags & 2 != 0 {
                "ash_wand"
            } else {
                "twig_wand"
            })
            .unwrap();
        let mut bar = Container::row(items::PLACES);
        bar.put(0, Stack { kind, n: 1, own: 1 });
        // Quick keys named foods. Move the first matching stack, never a copy.
        let mut quick = Vec::new();
        for _ in 1..items::PLACES {
            quick.push(read_name(r)?);
        }
        for (i, id) in quick.iter().enumerate() {
            let Some(g) = goods::good(id).filter(|g| g.feeds != (0.0, 0.0)) else {
                continue;
            };
            let Some(bag) = containers.get_mut(items::SATCHEL) else {
                continue;
            };
            let Some(slot) = bag
                .slots()
                .iter()
                .position(|x| x.is_some_and(|item| kinds.get(item.kind).id == g.id))
            else {
                continue;
            };
            let stack = bag.slots()[slot].unwrap();
            bag.take_from(slot, stack.n);
            bar.put(i + 1, stack);
        }
        containers.insert(items::HOTBAR, bar);
    } else {
        if version == 11 {
            r.take(1)?;
        }
        let place = r.take(1)?[0];
        s.selected = (place < items::PLACES as u8).then_some(place);
        s.found_splinter_wand = if version >= 13 {
            match r.take(1)?[0] {
                0 => false,
                1 => true,
                _ => return Err(Corrupt),
            }
        } else {
            // Earlier saves only know about wands that still exist.
            wands.values().any(|kind| kind.id == web::SPLINTER)
        };
        for _ in 0..r.u32()? {
            let own = r.u32()?;
            let mana = r.f64()?;
            let wand = read_wand(r, mana, wands.get(&own).unwrap_or(&twig))?;
            there(own != 0 && s.wands.insert(own, wand).is_none())?;
        }
    }
    if r.u32()? > 0 {
        s.woke = Some(read_frame(r)?);
    }
    for _ in 0..r.u32()? {
        let kind = StationKind::named(&read_name(r)?);
        let frame = read_frame(r)?;
        s.stations.extend(kind.map(|kind| Station { kind, frame }));
    }
    let mut bridges = vec![];
    for _ in 0..r.u32()? {
        let (from, to) = (place(r)?, place(r)?);
        bridges.push(Bridge { from, to });
    }
    if version >= 14 {
        let n = r.u32()?;
        there(n <= 64)?;
        for _ in 0..n {
            let (from, to) = (place(r)?, place(r)?);
            there(from.dist(&to) > 1e-10)?;
            s.magic.plans.push(Bridge { from, to });
        }
    }
    for _ in 0..r.u32()? {
        let at = place(r)?;
        s.light_id += 1;
        if s.lit.len() >= 16 {
            s.lit.remove(0);
        }
        s.lit.push(super::survival::wand::Lit {
            id: s.light_id,
            at,
            until: r.u64()?,
            lasts: if version >= 12 { r.u64()? } else { 300 },
            range: if version >= 12 {
                let range = r.f64()?;
                there(range.is_finite() && range >= 0.)?;
                range
            } else {
                45.
            },
        });
    }
    for _ in 0..r.u32()? {
        let (chain, ring, side) = (r.u64()?, int(r)?, int(r)?);
        let index = r.take(1)?[0];
        let spot = Spot { chain, ring, side };
        s.growths.cut.insert((spot, index), r.u64()?);
    }
    for _ in 0..r.u32()? {
        let (chain, along, side) = (r.u64()?, int(r)?, int(r)?);
        let out = r.take(1)?[0] != 0;
        let (e, back) = (Entity(r.u64()?), r.u64()?);
        there(!out || is_creature(e))?;
        let out = out.then_some(e);
        s.homes
            .insert(Region { chain, along, side }, Tenant { out, back });
    }
    Ok(Tree {
        survival: s,
        bridges,
    })
}

/// The first sketch of the living tree had other plants and a wand of its own: you wake up
/// in the new one, where you were.
fn skip_sketch(r: &mut Reader<'_>) -> Result<Tree, save::LoadError> {
    r.take(8 + 8 + 1)?;
    for _ in 0..r.u32()? {
        read_name(r)?;
        read_frame(r)?;
    }
    Ok(Tree {
        survival: Survival::default(),
        bridges: vec![],
    })
}

/// `kept` has what you carried as soon as that is read, whatever comes after it.
fn read(bytes: &[u8], kept: &mut Kept) -> Result<Living, save::LoadError> {
    let mut r = Reader::new(bytes);
    let version = r.u32()?;
    if version == 0 || version > VERSION {
        return Err(save::LoadError::UnknownVersion(version));
    }
    match version {
        6 => kept.containers = satchel_of(&items::kinds(), &read_gathered(&mut r)?),
        7.. => read_items(&mut r, kept, version)?,
        _ => {}
    }
    if version >= 8 {
        kept.spells = Some(read_spells(&mut r)?);
    }
    let n = r.u32()? as usize;
    let state = save::load(r.take(n)?)?;
    let kind_of = |e: Entity| {
        let mut all = state.entities.iter();
        let s = all.find(|s| Entity::new(s.slot, s.gen) == e)?;
        Some(s.kind)
    };
    let is = |e: Entity, kind: u32| kind_of(e) == Some(kind);
    let is_creature = |e: Entity| kind_of(e).and_then(Kind::of).is_some();
    let place = |r: &mut Reader<'_>| {
        let at = read_position(r)?;
        let on = (mdot(&at.p, &at.p) + 1.0).abs() < 1e-3 * at.p[3] * at.p[3];
        let ok = on && known(&at);
        ok.then_some((at.cell, at.p))
            .ok_or(save::LoadError::Corrupt)
    };
    let there = |ok: bool| ok.then_some(()).ok_or(save::LoadError::Corrupt);
    there(state.entities.iter().all(|e| known(&e.pos)))?;
    let camera = Entity(r.u64()?);
    there(is(camera, KIND_CAMERA))?;
    let you = if r.take(1)?[0] == 0 {
        None
    } else {
        let body = Entity(r.u64()?);
        there(is(body, KIND_BODY))?;
        let f = read_frame(&mut r)?;
        let home = place(&mut r)?;
        let mut p = Player::new(f.cell, f.m);
        p.home = home;
        if r.take(1)?[0] != 0 {
            p.mode = Mode::Fly;
        }
        p.pitch = sane(r.f64()?, 1.6)?;
        p.fuel = sane(r.f64()?, 1.0)?;
        p.fly_speed = sane(r.f64()?, 1e7)?;
        if crate::player::tuning::OLD_FLY_SPEEDS.contains(&p.fly_speed) {
            p.fly_speed = crate::player::tuning::FLY_SPEED;
        }
        for x in p.vel.iter_mut().chain(&mut p.fly_vel) {
            *x = sane(r.f64()?, 1e4)?;
        }
        Some((body, p))
    };
    let n = r.u32()?;
    let mut creatures = vec![];
    for _ in 0..n {
        let e = Entity(r.u64()?);
        there(is_creature(e))?;
        let parts = if version >= 4 { r.u32()? } else { 1 };
        there((1..=MAX_PARTS).contains(&parts))?;
        let body: Result<_, _> = (0..parts).map(|_| read_frame(&mut r)).collect();
        creatures.push((e, body?));
    }
    let sun = if version >= 2 && r.take(1)?[0] != 0 {
        let cell = Cell::new(r.i64()?, r.i64()?, r.i64()?);
        // it was put there from a place in the world
        there(known(&Position::new(cell, to_h(0.5, 0.5, 1.5))))?;
        Some(Ideal {
            cell,
            at: [sane(r.f64()?, 1e9)?, sane(r.f64()?, 1e9)?],
        })
    } else {
        None
    };
    let mut home = you.as_ref().map(|(_, p)| p.home);
    let mut wild = vec![];
    if version >= 3 {
        home = Some(place(&mut r)?);
        for _ in 0..r.u32()? {
            let e = Entity(r.u64()?);
            there(is_creature(e))?;
            wild.push(e);
        }
    }
    if version == 5 {
        kept.containers = satchel_of(&items::kinds(), &read_gathered(&mut r)?);
    }
    let mut memories = vec![];
    if version >= 7 {
        for _ in 0..r.u32()? {
            let e = Entity(r.u64()?);
            let n = r.u32()? as usize;
            memories.push((e, r.take(n)?.to_vec()));
        }
    }
    let survival = match version {
        9 => Some(skip_sketch(&mut r)?),
        10.. => Some(read_survival(
            &mut r,
            version,
            &mut kept.containers,
            &kept.lying,
            is_creature,
        )?),
        _ => None,
    };
    Ok(Living {
        survival,
        state,
        camera,
        you,
        creatures,
        sun,
        home,
        wild,
        memories,
    })
}

#[cfg(test)]
mod tests {
    use super::super::creatures::tests::{creature, run, small_branch, spider};
    use super::*;
    use h3_sim::walker::Order;

    /// How a save comes back that doesn't know where you had been.
    const BEFORE_PLACES: Loaded = Loaded::NewTrees;

    #[test]
    fn old_grafts_take_their_new_names() {
        assert_eq!(graft_name("graft_gravity", 13), "graft_float");
        assert_eq!(graft_name("graft_bind", 13), "graft_construct");
        assert_eq!(graft_name("graft_bind", 12), "graft_construct");
        assert_eq!(graft_name("graft_bind", VERSION), "graft_bind");
        assert_eq!(graft_name("graft_sail", 13), "graft_sail");
        // what was Gravity is now Float, a spell and a recipe of its own
        assert!(Spell::of_graft(graft_name("graft_gravity", 13)).is_some());
        assert!(Knot::of_graft(graft_name("graft_bind", 13)).is_some());
    }

    const FORMAT3: &[u8] = include_bytes!("../../tests/data/world-format3.sav");
    const FORMAT4: &[u8] = include_bytes!("../../tests/data/world-format4.sav");
    const LIVING1: &[u8] = include_bytes!("../../tests/data/world-living1.sav");
    const LIVING2: &[u8] = include_bytes!("../../tests/data/world-living2.sav");
    const LIVING3: &[u8] = include_bytes!("../../tests/data/world-living3.sav");
    const LIVING5: &[u8] = include_bytes!("../../tests/data/world-living5.sav");
    const LIVING6: &[u8] = include_bytes!("../../tests/data/world-living6.sav");

    const LIVING7: &[u8] = include_bytes!("../../tests/data/world-living7.sav");

    #[test]
    fn version_12_recognizes_a_splinter_wand_on_the_ground() {
        // Selected place and seven empty lists, before the first find was recorded.
        let bytes = [0; 1 + 7 * 4];
        let w = World::new(quick());
        let kind = w.item_kinds().by_id(web::SPLINTER).unwrap();
        let dropped = [(Entity(1), Lying::new(Stack::of(kind, 1), w.body_frame()))];
        for lying in [&dropped[..], &[]] {
            let tree = read_survival(
                &mut Reader::new(&bytes),
                12,
                &mut Containers::default(),
                lying,
                |_| false,
            )
            .unwrap();
            assert_eq!(tree.survival.found_splinter_wand, !lying.is_empty());
        }
    }

    fn quick() -> WorldParams {
        WorldParams {
            view: 1.0,
            voxel_range: 0.2,
            voxel_m: 4.0,
            ..WorldParams::default()
        }
    }

    /// You, your speed and view, and a spider half way round a branch are where they
    /// were; handles from before the save still work.
    #[test]
    fn a_save_brings_back_you_and_the_creatures() {
        let mut w = small_branch(3.0);
        let e = spider(&mut w);
        w.order_creatures(Some(Order::walk(1.5, 0.4)));
        w.player.pitch = -0.4;
        run(&mut w, 200);
        w.enqueue(Command::Damage {
            e: w.engine.body,
            amount: 30.0,
        });
        run(&mut w, 1);
        let bytes = w.save();
        let mut v = small_branch(3.0);
        assert_eq!(v.load(&bytes), Ok(Loaded::Whole));
        assert_eq!(v.engine_tick(), w.engine_tick());
        assert_eq!(v.fingerprint(), w.fingerprint());
        assert_eq!(v.player.frame.0, w.player.frame.0);
        assert_eq!(v.player.pitch, w.player.pitch);
        assert_eq!(v.body_health(), Some(70.0));
        assert_eq!(v.shown.m.0, w.player.frame.0, "shown where it is");
        run(&mut v, 2);
        let there = v.creatures().next().expect("the spider");
        assert_eq!(there.entity, e);
        let was = w.creatures.walkers[&e].frame;
        assert!(was.anchor.pos().dist(&there.frame.anchor.pos()) * w.params.r_meters < 0.1);
        let turned = rot_axis_angle(&was.anchor.turn_to(&there.frame.anchor)).1;
        assert!(turned < 0.05, "it faces {turned} rad elsewhere");
        // the spider's handle still means the spider
        v.enqueue(Command::Damage { e, amount: 1e9 });
        run(&mut v, 1);
        assert_eq!(v.creatures().count(), 0);
        assert!(!v.is_dead());
    }

    /// The flight speed you chose is kept; one that was never touched follows the default.
    #[test]
    fn the_flight_speed_is_kept_if_it_was_chosen() {
        use crate::player::tuning::{FLY_SPEED, OLD_FLY_SPEEDS};
        for (saved, loaded) in [
            (90.0, 90.0),
            (OLD_FLY_SPEEDS[0], FLY_SPEED),
            (OLD_FLY_SPEEDS[1], FLY_SPEED),
        ] {
            let mut w = small_branch(3.0);
            w.player.fly_speed = saved;
            let bytes = w.save();
            assert_eq!(w.load(&bytes), Ok(Loaded::Whole));
            assert_eq!(w.player.fly_speed, loaded);
        }
    }

    #[test]
    fn a_creature_just_past_the_edge_does_not_spoil_the_save() {
        let mut w = small_branch(3.0);
        let e = spider(&mut w);
        let mut f = Frame {
            cell: Cell::new(0, 0, 0),
            m: M4::IDENTITY,
        };
        for _ in 0..33 {
            f.m = f.m.mul(&boost([1.0, 0.0, 0.0], 1.0));
            f.rechart();
        }
        assert!(!f.pos().in_world());
        w.engine.store.set_pos(e, f.pos());
        let bytes = w.save();
        assert_eq!(small_branch(3.0).load(&bytes), Ok(Loaded::Whole));
    }

    #[test]
    fn a_save_made_while_dead_brings_you_back_alive() {
        let mut w = small_branch(3.0);
        w.player.set_home();
        let home = w.player.home;
        w.enqueue(Command::Damage {
            e: w.engine.body,
            amount: 1e9,
        });
        w.update(TICK_S, &FrameInput::default());
        assert!(w.is_dead());
        let bytes = w.save();
        let mut w = small_branch(3.0);
        w.load(&bytes).unwrap();
        assert!(!w.is_dead());
        assert!(w.body_health().is_some());
        assert!(w.engine.store.alive(w.engine.camera));
        assert_eq!(w.player.home, home);
        assert!(w.player.home_distance() * w.params.r_meters < 0.1);
    }

    #[test]
    fn a_format_3_save_still_loads() {
        let mut w = World::new(quick());
        assert_eq!(w.load(FORMAT3), Ok(BEFORE_PLACES));
        assert_eq!((w.edits().len(), w.lamps().count()), (20, 1));
        assert!(!w.is_dead());
        assert!(w.player.home_distance() < 1e-6, "at the spawn");
    }

    /// Killed, but the tick that takes it away is still to come: time may stand still.
    #[test]
    fn a_save_in_the_moment_of_a_kill_is_whole() {
        for kind in [KIND_SPIDER, KIND_CENTIPEDE] {
            let mut w = small_branch(3.0);
            let e = creature(&mut w, kind);
            w.hurt(e, 1e9);
            let bytes = w.save();
            let mut v = small_branch(3.0);
            assert_eq!(v.load(&bytes), Ok(Loaded::Whole));
            run(&mut v, 2);
            assert_eq!(v.creatures().count(), 0);
        }
    }

    /// From before the wood had materials: digs, fills, a box, a lamp, a moved sun, and
    /// a beetle that hunts you.
    #[test]
    fn a_format_4_save_still_loads() {
        let mut w = World::new(quick());
        w.wild = true;
        assert_eq!(w.load(FORMAT4), Ok(BEFORE_PLACES));
        let fills = w.edits().ops.iter().filter(|o| o.mode == EditMode::Fill);
        assert_eq!((w.edits().len(), fills.count()), (10, 3));
        assert_eq!(w.lamps().count(), 1);
        assert_eq!(w.body_health(), Some(70.0));
        assert!(w.sun_moved());
        run(&mut w, 2);
        assert_eq!(w.creatures().next().unwrap().kind, KIND_BEETLE);
        w.sync_streamer();
        assert_eq!(w.gathered(), Tally::default(), "nobody was paid back then");
    }

    /// From before the sun could be moved.
    #[test]
    fn a_save_with_an_older_living_part_still_loads() {
        let mut w = World::new(quick());
        w.player.pitch = 0.3;
        w.update(TICK_S, &FrameInput::default());
        w.move_sun();
        assert_eq!(w.load(LIVING1), Ok(BEFORE_PLACES));
        assert_eq!(w.lamps().count(), 1);
        assert_eq!(w.body_health(), Some(70.0));
        assert!(w.player.home_distance() * w.params.r_meters < 1.0);
        assert!(!w.sun_moved(), "that save has the sun in its place");
        run(&mut w, 2);
        assert_eq!(w.creatures().count(), 1);
    }

    /// From before home and wild spiders had a place of their own in it.
    #[test]
    fn a_save_from_before_the_beacon_still_loads() {
        let mut w = World::new(quick());
        assert_eq!(w.load(LIVING2), Ok(BEFORE_PLACES));
        assert_eq!(w.body_health(), Some(70.0));
        assert!(w.sun_moved());
        assert!(w.player.home_distance() * w.params.r_meters < 1.0);
        assert!(w.fights.wild.is_empty());
        run(&mut w, 2);
        assert_eq!(w.creatures().count(), 1);
    }

    /// From before creatures had several parts.
    #[test]
    fn a_save_from_before_long_bodies_still_loads() {
        let mut w = World::new(quick());
        assert_eq!(w.load(LIVING3), Ok(BEFORE_PLACES));
        assert_eq!(w.body_health(), Some(70.0));
        assert!(w.sun_moved());
        assert_eq!(w.fights.wild.len(), 1);
        w.wild = true; // or a wild one is taken away
        run(&mut w, 2);
        let all: Vec<_> = w.creatures().collect();
        assert_eq!((all.len(), all[0].kind), (1, KIND_SPIDER));
        assert_eq!(w.engine.store.health(all[0].entity), Some(60.0));
    }

    /// From when what you gathered came last.
    #[test]
    fn a_save_from_when_the_count_came_last_still_loads() {
        let mut w = World::new(quick());
        assert_eq!(w.load(LIVING5), Ok(BEFORE_PLACES));
        assert_eq!((w.edits().len(), w.body_health()), (8, Some(70.0)));
        let mut have = Tally::default();
        have[materials::BARK] = 40_149_750;
        assert_eq!(w.gathered(), have);
    }

    /// Bent round a branch, or in the air, they are as they were.
    #[test]
    fn a_save_keeps_bent_and_flying_bodies() {
        let mut w = small_branch(3.0);
        let e = creature(&mut w, KIND_CENTIPEDE);
        w.order_creatures(Some(Order::walk(2.0, 1.2)));
        run(&mut w, 200);
        let mut v = small_branch(3.0);
        assert_eq!(v.load(&w.save()), Ok(Loaded::Whole));
        run(&mut v, 2);
        let parts = |w: &World| {
            let body = w.creatures.walkers[&e].body();
            body.map(|f| f.anchor.pos()).collect::<Vec<_>>()
        };
        let (a, b) = (parts(&w), parts(&v));
        assert_eq!((a.len(), b.len()), (12, 12));
        for (a, b) in a.iter().zip(&b) {
            assert!(a.dist(b) * w.params.r_meters < 0.1);
        }

        let mut w = small_branch(3.0);
        let e = creature(&mut w, KIND_BEETLE);
        let climb = Some(3.0);
        w.order_creatures(Some(Order {
            ahead: 0.0,
            turn: 0.0,
            climb,
        }));
        run(&mut w, 120);
        assert_eq!(v.load(&w.save()), Ok(Loaded::Whole));
        v.order_creatures(Some(Order {
            ahead: 0.0,
            turn: 0.0,
            climb: Some(0.0),
        }));
        run(&mut v, 60);
        let (a, b) = (&w.creatures.walkers[&e], &v.creatures.walkers[&e]);
        assert!(b.flies());
        let apart = a.frame.anchor.pos().dist(&b.frame.anchor.pos()) * w.params.r_meters;
        assert!(apart < 0.5, "it is {apart} m from where it flew");
    }

    #[test]
    fn the_sun_stays_where_you_put_it() {
        let mut w = small_branch(3.0);
        w.player.pitch = 0.3;
        run(&mut w, 1);
        w.move_sun();
        let sun = w.lights.sun;
        assert!(sun.is_some());
        let bytes = w.save();
        w.sun_back();
        assert_eq!(w.load(&bytes), Ok(Loaded::Whole));
        assert_eq!(w.lights.sun, sun);
        w.enter_world(TestWorld::Cylinder, Some(5.0));
        assert!(!w.sun_moved(), "a new world has its own");
    }

    /// Whatever is cut off or damaged is refused, never a panic, and the world stays
    /// as it was.
    #[test]
    fn damaged_saves_keep_what_they_can() {
        let mut w = small_branch(3.0);
        w.add_lamp(Lamp {
            cell: w.player.cell,
            pos: w.player.pos(),
        });
        spider(&mut w);
        let wood = w.items.kinds.by_id("wood").unwrap();
        let kinds = w.items.kinds.clone();
        let satchel = w.items.containers.get_mut(items::SATCHEL).unwrap();
        assert_eq!(satchel.add(&kinds, wood, 5), 0);
        let mut there = w.body_frame();
        there.step([20.0, 0.0, 0.0]);
        w.lay(Lying::new(Stack::of(wood, 7), there));
        let good = w.save();
        let before = w.fingerprint();
        for n in 0..good.len() {
            assert!(w.load(&good[..n]).is_err(), "cut at {n}");
        }
        assert_eq!(w.fingerprint(), before, "a cut save changes nothing");
        let living = w.save_living().len();
        let mut count = vec![];
        w.write_items(&mut count);
        let mut damaged = vec![];
        for i in good.len() - living + 4 + count.len()..good.len() {
            let mut bad = good.clone();
            bad[i] ^= 0xff;
            if edits::load(&bad).is_ok_and(|l| read_living(&l.tail).is_err()) {
                damaged.push(bad);
            }
        }
        assert!(damaged.len() > living / 4, "{} of {living}", damaged.len());
        // your work survives damage to who was where
        for bad in [&damaged[4], &damaged[damaged.len() / 2]] {
            w.clear_lamps();
            w.clear_items();
            assert_eq!(w.load(bad), Ok(Loaded::TerrainOnly));
            assert_eq!(w.gathered()[materials::WOOD], 5);
            assert_eq!(w.items().count(), 1, "what lay on the ground lies there");
            assert_eq!(w.lamps().count(), 1);
            assert!(!w.is_dead() && w.body_pos().in_world());
        }
        assert_eq!(w.load(&good), Ok(Loaded::Whole));
    }

    /// The first with a satchel: wood and resin in it, bark and burl on
    /// the ground, the burl still falling, and a spider that is after you.
    #[test]
    fn the_first_save_with_items_opens() {
        let mut w = World::new(quick());
        assert_eq!(w.load(LIVING7), Ok(Loaded::Whole));
        let kinds = w.item_kinds().clone();
        let id = |name| kinds.by_id(name).unwrap();
        let c = w.containers().get(items::SATCHEL).unwrap();
        let full = c.slots().iter().enumerate();
        let full: Vec<_> = full.filter_map(|(i, s)| Some((i, (*s)?))).collect();
        let stack = |name, n| Stack::of(id(name), n);
        assert_eq!(
            full,
            [(0, stack("wood", 1_234_567)), (4, stack("resin", 89))]
        );
        let lying: Vec<_> = w
            .items
            .by_age()
            .iter()
            .map(|(_, l)| (l.stack, l.still))
            .collect();
        assert_eq!(
            lying,
            [(stack("bark", 4_000_000), true), (stack("burl", 5), false)]
        );
        let mut all = vec![];
        let store = &w.engine.store;
        store.each(&mut |e| all.extend(store.kind(e).map(|k| (e, k))));
        let mind = w.minds.memories(all.into_iter());
        assert_eq!(mind.len(), 1);
    }

    /// Whatever grows in new worlds, those from before it keep the trees around you.
    #[test]
    fn old_saves_keep_their_trees() {
        for bytes in [
            FORMAT3, FORMAT4, LIVING1, LIVING2, LIVING3, LIVING5, LIVING6,
        ] {
            let mut w = World::new(quick());
            w.load(bytes).unwrap();
            let (p, here) = (w.built(), w.body_pos());
            let near = crate::visibility::rooted_within(&p, here.cell, &here.p, 6.0);
            assert!(!near.is_empty());
            for c in near {
                assert_eq!(crate::tree::version_of(&p, c.slot), 1);
            }
        }
    }

    /// The last one from before saves knew where you had been. You stood, dug and were at
    /// home 9 R from the start, so the trees there stay as they were, and around the start.
    #[test]
    fn a_save_without_places_gets_them_from_what_it_holds() {
        let mut w = World::new(quick());
        assert_eq!(w.load(LIVING6), Ok(BEFORE_PLACES));
        assert_eq!((w.lamps().count(), w.body_health()), (1, Some(70.0)));
        assert!(w.edits().len() > 3);
        let here = w.body_pos();
        assert!(here.from_start() > 5.0, "{} R", here.from_start());
        assert!(!w.is_dead() && w.player.home_distance() < 0.05);
        let start = crate::tree::anchor(w.params.seed, spawn_slot());
        let all = w.been.all();
        assert!(all.iter().all(|p| p.version == 1));
        for (what, at) in [("start", start), ("you", here)] {
            assert!(all.iter().any(|p| p.at.dist(&at) <= 1.0), "{what}");
        }
        for o in &w.edits().ops {
            let at = Position::new(o.cell, o.center);
            assert!(all.iter().any(|p| p.at.dist(&at) <= 1.0));
        }
        assert!(all.len() < 6, "{}", all.len());
        // some may be missing, and later saves of this world still say so
        let bytes = w.save();
        assert_eq!(w.load(&bytes), Ok(Loaded::Whole));
        assert!(w.been.guessed);
        w.enter_world(TestWorld::Default, None);
        assert!(!w.been.guessed);
    }

    /// Where you go is in the save, a place for each R, and comes back with it.
    #[test]
    fn a_save_knows_where_you_have_been() {
        let mut w = World::new(quick());
        run(&mut w, 1);
        assert_eq!(w.been.all().len(), 1);
        let start = w.body_pos();
        let mut f = w.body_at();
        for i in 1..=12 {
            f.m = f.m.mul(&boost([1.0, 0.0, 0.0], 0.4));
            f.rechart();
            w.teleport_to(f.pos());
            run(&mut w, 1);
            let far = start.dist(&w.body_pos());
            let n = w.been.all().len() as f64;
            assert!(
                n <= far + 1.1 && n >= far / 1.5,
                "{n} places after step {i}"
            );
        }
        let been = w.been.clone();
        let bytes = w.save();
        let mut v = World::new(quick());
        assert_eq!(v.load(&bytes), Ok(Loaded::Whole));
        assert_eq!(v.been.all(), been.all());
        // back the way you came: nothing new
        v.teleport_to(start);
        run(&mut v, 1);
        assert_eq!(v.been.all(), been.all());
        // other trees are another world: all you know of it is where you come back to...
        v.params.seed += 1;
        v.regenerate();
        let home = Position::new(v.player.home.0, v.player.home.1);
        assert_eq!(v.been.all().len(), 1);
        assert!(v.been.all()[0].at.dist(&home) < 1e-9);
        // ...until you put the settings back
        v.params.seed -= 1;
        v.regenerate();
        assert_eq!(v.been.all(), been.all());
        // and so is a new start
        v.enter_world(TestWorld::Cylinder, Some(5.0));
        run(&mut v, 1);
        assert!(v.been.all().is_empty(), "no trees, no places");
    }

    /// Other settings keep your digging and your lamps, so those places are known.
    #[test]
    fn digging_and_lamps_have_places_in_a_rebuilt_world() {
        let mut w = World::new(quick());
        assert_eq!(w.load(LIVING6), Ok(BEFORE_PLACES));
        w.params.rules.foliage = 0.5;
        w.regenerate();
        assert!(!w.been.guessed);
        let works: Vec<Position> = w
            .edits()
            .ops
            .iter()
            .map(|o| Position::new(o.cell, o.center))
            .chain(
                w.lamps_to_save()
                    .iter()
                    .map(|x| Position::new(x.cell, x.pos)),
            )
            .collect();
        assert!(works.len() > 4);
        for at in works {
            assert!(w.been.all().iter().any(|p| p.at.dist(&at) <= 1.0));
        }
        assert!(w.been.all().iter().all(|p| p.version == GEN_VERSION));
    }

    /// One from a newer game changes nothing here.
    #[test]
    fn a_save_with_unknown_trees_is_refused() {
        let mut w = World::new(quick());
        run(&mut w, 1);
        let mut newer = w.save();
        newer[8..16].copy_from_slice(&(GEN_VERSION + 1).to_le_bytes());
        let before = (w.fingerprint(), w.been.clone());
        let refused = Err(edits::LoadError::UnknownRules(GEN_VERSION + 1));
        assert_eq!(w.load(&newer), refused);
        assert_eq!((w.fingerprint(), w.been.clone()), before);
    }
}
