//! Trees as they are drawn where there is no voxel terrain: which meshes there are, how
//! fine each one is, and when one replaces another.
//!
//! * **Near trees** (any part within [`PIECES_WITHIN`], and every dug one) are drawn piece
//!   by piece, each piece at its own level of detail.
//! * **Far trees** are drawn a group at a time: neighbouring slots share one mesh, made for
//!   where the viewer stands and in the chart of that cell, so it is most exact when seen
//!   from there. Trees nobody has been near are grown for it and forgotten again.
//! * **Nearest first**, within a time budget per round, so the rest of the streamer goes on.
//! * **No holes.** A mesh stays until what replaces it has been uploaded.

use crate::edits::EditOp;
use crate::frame::Position;
use crate::lod::*;
use crate::lorentz::*;
use crate::mesh::MeshData;
use crate::params::WorldParams;
use crate::solid::Solid;
use crate::stream::{Draw, MeshEvent, MeshKind};
use crate::testworld::TestWorld;
use crate::tiling::*;
use crate::tree::generate;
use crate::visibility::SlotCand;
use h3_space::cull::Ball;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

/// Tubes are drawn slightly thinner than the terrain, so voxels cover them where
/// both exist and tubes only show where voxels are missing.
pub const TUBE_SCALE: f64 = 0.97;
/// Trees with a part nearer than this (R) are drawn piece by piece...
const PIECES_WITHIN: f64 = 1.0;
/// ...until they are this much farther away.
const PIECES_SLACK: f64 = 0.25;
/// How far (R) the viewer may move before a far mesh has to be made again.
const MARGIN: f64 = 0.4;
/// Far trees are looked over each time the viewer has moved this far (R).
const LOOK_EVERY: f64 = 0.1;
/// Slots per side of a group: `1 << GROUP`.
const GROUP: u32 = 3;
/// Time for near and for far meshes per round (s).
const PIECES_TIME: f64 = 0.02;
const FAR_TIME: f64 = 0.01;

type PieceKey = (Cell, usize);

/// A mesh the front end has or is getting. Without triangles there is none to send.
#[derive(Clone, Copy, Debug)]
struct Mesh {
    id: Option<u64>,
    cell: Cell,
    tris: usize,
}

/// A mesh on screen and the one that is to replace it.
#[derive(Debug)]
struct Swap<L> {
    shown: Option<(Mesh, L)>,
    coming: Option<(Mesh, L)>,
}

impl<L> Default for Swap<L> {
    fn default() -> Self {
        Swap {
            shown: None,
            coming: None,
        }
    }
}

impl<L> Swap<L> {
    fn latest(&self) -> Option<&L> {
        self.coming.as_ref().or(self.shown.as_ref()).map(|x| &x.1)
    }
    fn ids(&self) -> impl Iterator<Item = u64> + '_ {
        let of = |x: &Option<(Mesh, L)>| x.as_ref().and_then(|x| x.0.id);
        of(&self.shown).into_iter().chain(of(&self.coming))
    }
}

/// How a piece is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    level: u8,
    /// `WorldParams::detail` it was made with.
    detail: f64,
    /// Dug pieces have no bark: the terrain draws it.
    bark: bool,
}

/// What a far mesh was made for.
#[derive(Clone, Debug)]
struct Made {
    /// Where the viewer was (an index into `Tubes::stood`).
    from: u32,
    /// The slots whose trees are in it.
    slots: Vec<Cell>,
}

enum Owner {
    Piece(PieceKey),
    Group(Cell),
}

struct Job {
    group: Cell,
    slots: Vec<Cell>,
    /// The mesh there is would do, if none of these has anything to show.
    unless: Option<Vec<Cell>>,
}

/// What became of a [`Job`].
struct Done {
    group: Cell,
    /// None: the mesh there is stays.
    mesh: Option<MeshData>,
    seen: Vec<Cell>,
    /// Trees with nothing to be seen, and how far one can move before that changes.
    unseen: Vec<(Cell, f64)>,
    nearest: f64,
}

/// Looks at trees from one place.
struct FarMesher<'a> {
    params: &'a WorldParams,
    solids: &'a HashMap<Cell, Arc<Solid>>,
    quiet: &'a HashMap<Cell, (u32, f64)>,
    here: Position,
}

impl FarMesher<'_> {
    fn tree(&self, m: &mut MeshData, slot: Cell) -> Drawn {
        let v = Viewer {
            at: self.here.in_chart(slot),
            detail: self.params.detail,
            sight: self.params.sight(),
            margin: MARGIN,
        };
        let map = chart_map(slot, self.here.cell);
        match self.solids.get(&slot) {
            Some(t) => far_solid(m, &map, t, &v),
            None if self.params.test == TestWorld::Default => {
                far_growth(m, &map, self.params, slot, &v)
            }
            None => far_solid(m, &map, &generate(self.params, slot), &v),
        }
    }

    fn run(&self, job: &Job) -> Done {
        let mut done = Done {
            group: job.group,
            mesh: None,
            seen: vec![],
            unseen: vec![],
            nearest: f64::INFINITY,
        };
        if let Some(new) = &job.unless {
            let mut scratch = MeshData::default();
            for &slot in new {
                let drawn = self.tree(&mut scratch, slot);
                if !drawn.any {
                    done.unseen.push((slot, drawn.good_for));
                }
            }
            if done.unseen.len() == new.len() {
                return done;
            }
            done.unseen.clear();
        }
        let mut m = MeshData::default();
        for &slot in job.slots.iter().filter(|s| !self.quiet.contains_key(s)) {
            let drawn = self.tree(&mut m, slot);
            if !drawn.any {
                done.unseen.push((slot, drawn.good_for));
                continue;
            }
            done.seen.push(slot);
            if let Some(b) = m.parts.last() {
                let d = hdist(&self.here.p, &b.center) - b.radius();
                done.nearest = done.nearest.min(d);
            }
        }
        done.mesh = Some(m);
        done
    }
}

/// What the trees need from the streamer for one round.
pub struct Ctx<'a> {
    pub params: &'a WorldParams,
    pub cell: Cell,
    pub p: V4,
    /// Whole trees around the viewer, nearest first.
    pub near: &'a [SlotCand],
    /// Every tree that may be seen, nearest first.
    pub slots: &'a [SlotCand],
    pub solids: &'a HashMap<Cell, Arc<Solid>>,
    /// Pieces that edits touched.
    pub edited: &'a HashMap<PieceKey, Vec<Cell>>,
    pub next_id: &'a mut u64,
    pub events: &'a mut Vec<MeshEvent>,
}

#[derive(Default)]
pub struct Tubes {
    pieces: HashMap<PieceKey, Swap<Look>>,
    /// Trees drawn piece by piece.
    near: HashSet<Cell>,
    /// Those of them with every piece on screen: the far mesh may let go of them.
    settled: HashSet<Cell>,
    groups: HashMap<Cell, Swap<Made>>,
    /// Trees with nothing to be seen, from where, and how far one can move from there
    /// before that changes.
    quiet: HashMap<Cell, (u32, f64)>,
    /// Places far trees were looked at from.
    stood: HashMap<u32, Position>,
    now: u32,
    /// Groups to look at, farthest first.
    queue: Vec<Job>,
    owners: HashMap<u64, Owner>,
    pieces_dirty: bool,
    pieces_from: Option<Position>,
    far_from: Option<Position>,
    draws_dirty: bool,
}

/// The group of slots that `slot` is drawn with from afar.
fn group_of(slot: Cell) -> Cell {
    Cell::new(slot.i >> GROUP, slot.j >> GROUP, slot.k)
}

impl Tubes {
    pub fn clear(&mut self, events: &mut Vec<MeshEvent>) {
        for id in self.owners.keys() {
            events.push(MeshEvent::Remove { id: *id });
        }
        *self = Tubes {
            draws_dirty: true,
            ..Default::default()
        };
    }

    /// The trees around changed: look at everything again.
    pub fn look_again(&mut self) {
        self.pieces_dirty = true;
        self.far_from = None;
    }

    /// The view distance or the level of detail changed: make everything again.
    pub fn remake(&mut self) {
        self.stood.clear();
        self.quiet.clear();
        self.queue.clear();
        self.look_again();
    }

    /// One round of work. Returns whether what is drawn changed.
    pub fn update(&mut self, ctx: &mut Ctx) -> bool {
        let here = Position::new(ctx.cell, ctx.p);
        let moved = |from: &Option<Position>, by| from.is_none_or(|f| f.dist(&here) > by);
        if std::mem::take(&mut self.pieces_dirty) || moved(&self.pieces_from, 0.03) {
            self.pieces_from = Some(here);
            self.update_pieces(ctx);
        }
        if moved(&self.far_from, LOOK_EVERY) {
            self.far_from = Some(here);
            self.look_far(ctx, here);
        }
        self.make_far(ctx);
        std::mem::take(&mut self.draws_dirty)
    }

    /// The front end has these meshes now: they take the place of the old ones.
    pub fn uploaded(&mut self, ids: &[u64], events: &mut Vec<MeshEvent>) {
        fn swap<L>(s: &mut Swap<L>, id: u64) -> Option<u64> {
            if s.coming.as_ref().is_none_or(|c| c.0.id != Some(id)) {
                return None;
            }
            let old = std::mem::replace(&mut s.shown, s.coming.take());
            old.and_then(|o| o.0.id)
        }
        for id in ids {
            let old = match self.owners.get(id) {
                Some(Owner::Piece(k)) => self.pieces.get_mut(k).and_then(|s| swap(s, *id)),
                Some(Owner::Group(g)) => self.groups.get_mut(g).and_then(|s| swap(s, *id)),
                None => continue,
            };
            if let Some(old) = old {
                self.remove(old, events);
            }
            self.pieces_dirty = true;
            self.draws_dirty = true;
        }
    }

    pub fn draws(&self) -> Vec<Draw> {
        let on = |m: &Mesh| m.id.map(|id| Draw { id, cell: m.cell });
        let pieces = self.pieces.values().filter_map(|s| s.shown.as_ref());
        let groups = self.groups.values().filter_map(|s| s.shown.as_ref());
        let mut draws: Vec<Draw> = pieces.filter_map(|s| on(&s.0)).collect();
        draws.extend(groups.filter_map(|s| on(&s.0)));
        draws
    }

    /// Triangles and meshes on screen.
    pub fn count(&self) -> (usize, usize) {
        let pieces = self.pieces.values().filter_map(|s| s.shown.as_ref());
        let groups = self.groups.values().filter_map(|s| s.shown.as_ref());
        pieces
            .map(|s| s.0)
            .chain(groups.map(|s| s.0))
            .filter(|m| m.id.is_some())
            .fold((0, 0), |n, m| (n.0 + m.tris, n.1 + 1))
    }

    /// Whether everything that can be seen from here is on screen.
    pub fn settled(&self) -> bool {
        !self.pieces_dirty
            && self.far_from.is_some()
            && self.queue.is_empty()
            && self.pieces.values().all(|s| s.coming.is_none())
            && self.groups.values().all(|s| s.coming.is_none())
    }

    #[cfg(test)]
    pub(crate) fn ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.owners.keys().cloned()
    }

    fn remove(&mut self, id: u64, events: &mut Vec<MeshEvent>) {
        self.owners.remove(&id);
        events.push(MeshEvent::Remove { id });
    }

    /// Announce a new mesh for `owner`; `d` is its distance.
    fn send(&mut self, ctx: &mut Ctx, owner: Owner, cell: Cell, data: MeshData, d: f64) -> Mesh {
        let tris = data.tris();
        if tris == 0 {
            return Mesh {
                id: None,
                cell,
                tris,
            };
        }
        let id = *ctx.next_id;
        *ctx.next_id += 1;
        self.owners.insert(id, owner);
        ctx.events.push(MeshEvent::Add {
            id,
            kind: MeshKind::Tube,
            data,
            priority: d.max(0.0) as f32,
        });
        Mesh {
            id: Some(id),
            cell,
            tris,
        }
    }

    /// Put `new` in line for `swap`. A mesh without triangles needs no upload and takes
    /// its place at once. Returns the meshes this leaves without a use.
    fn put<L>(swap: &mut Swap<L>, new: (Mesh, L)) -> Vec<u64> {
        let mut gone: Vec<u64> = vec![];
        gone.extend(swap.coming.take().and_then(|c| c.0.id));
        if new.0.id.is_some() {
            swap.coming = Some(new);
        } else {
            gone.extend(swap.shown.replace(new).and_then(|s| s.0.id));
        }
        gone
    }

    /// Choose the trees that are drawn piece by piece, and mesh their pieces.
    fn update_pieces(&mut self, ctx: &mut Ctx) {
        let ph = to_half(&ctx.p);
        let sight = ctx.params.sight();
        let dug: HashSet<Cell> = ctx.edited.keys().map(|k| k.0).collect();
        let mut near = HashSet::new();
        let mut want: Vec<(PieceKey, f64)> = vec![];
        for c in ctx.near {
            let Some(t) = ctx.solids.get(&c.slot) else {
                continue;
            };
            let d: Vec<f64> = t
                .pieces
                .iter()
                .map(|pc| block_dist(ph, ctx.cell, pc.chunk, 1.0 / 8.0, 2.0) - pc.margin)
                .collect();
            let slack = if self.near.contains(&c.slot) {
                PIECES_SLACK
            } else {
                0.0
            };
            let close = d.iter().any(|d| *d < PIECES_WITHIN + slack);
            if close || dug.contains(&c.slot) {
                near.insert(c.slot);
                let seen = d.iter().enumerate().filter(|(_, d)| **d < sight);
                want.extend(seen.map(|(pi, d)| ((c.slot, pi), *d)));
            }
        }
        want.sort_by(|a, b| a.1.total_cmp(&b.1));
        let missing: Vec<(PieceKey, f64, Look)> = want
            .iter()
            .filter_map(|&(k, d)| {
                let now = self.pieces.get(&k).and_then(|s| s.latest());
                let look = Look {
                    level: level_at(d, now.map(|n| n.level)),
                    detail: ctx.params.detail,
                    bark: !ctx.edited.contains_key(&k),
                };
                (now != Some(&look)).then_some((k, d, look))
            })
            .collect();
        let t0 = Instant::now();
        for batch in missing.chunks(32) {
            if t0.elapsed().as_secs_f64() > PIECES_TIME {
                self.pieces_dirty = true;
                break;
            }
            let solids = ctx.solids;
            let meshes: Vec<MeshData> = batch
                .par_iter()
                .map(|&((slot, pi), _, look)| {
                    let t = &solids[&slot];
                    let pc = &t.pieces[pi];
                    let mut m =
                        piece_at_level(t, pc, look.bark, look.level, look.detail, TUBE_SCALE);
                    m.parts = Ball::around(&m.pos).into_iter().collect();
                    m
                })
                .collect();
            for (&(k, d, look), data) in batch.iter().zip(meshes) {
                let chunk = ctx.solids[&k.0].pieces[k.1].chunk;
                let mesh = self.send(ctx, Owner::Piece(k), chunk, data, d);
                for id in Self::put(self.pieces.entry(k).or_default(), (mesh, look)) {
                    self.remove(id, ctx.events);
                }
            }
            self.draws_dirty = true;
        }
        // trees with every piece on screen no longer need the far mesh
        let mut settled = near.clone();
        for (k, _) in &want {
            if self.pieces.get(k).is_none_or(|s| s.shown.is_none()) {
                settled.remove(&k.0);
            }
        }
        // and pieces go once nobody wants them or the far mesh has their tree
        let wanted: HashSet<PieceKey> = want.iter().map(|w| w.0).collect();
        let seen: HashSet<Cell> = ctx.slots.iter().map(|c| c.slot).collect();
        let gone: Vec<PieceKey> = self
            .pieces
            .keys()
            .filter(|k| {
                !wanted.contains(k)
                    && (near.contains(&k.0) || !seen.contains(&k.0) || self.has_far(k.0))
            })
            .cloned()
            .collect();
        for k in gone {
            let ids: Vec<u64> = self
                .pieces
                .remove(&k)
                .iter()
                .flat_map(|s| s.ids())
                .collect();
            for id in ids {
                self.remove(id, ctx.events);
            }
            self.draws_dirty = true;
        }
        if near != self.near || settled != self.settled {
            // the far meshes have to take over or let go
            self.far_from = None;
        }
        (self.near, self.settled) = (near, settled);
    }

    /// Whether the far mesh on screen shows all there is to see of `slot`'s tree.
    fn has_far(&self, slot: Cell) -> bool {
        self.quiet.contains_key(&slot)
            || self
                .groups
                .get(&group_of(slot))
                .and_then(|s| s.shown.as_ref())
                .is_some_and(|(_, made)| made.slots.contains(&slot))
    }

    /// Find the groups of far trees whose mesh is missing, too coarse by now, or shows
    /// trees that are drawn piece by piece.
    fn look_far(&mut self, ctx: &mut Ctx, here: Position) {
        self.now += 1;
        self.stood.insert(self.now, here);
        let moved: HashMap<u32, f64> = self
            .stood
            .iter()
            .map(|(k, p)| (*k, p.dist(&here)))
            .collect();
        // still good at the next look
        let good =
            |from: u32, good_for: f64| moved.get(&from).is_some_and(|m| m + LOOK_EVERY < good_for);
        let mut groups: HashMap<Cell, Vec<Cell>> = HashMap::new();
        let mut order: Vec<Cell> = vec![];
        for c in ctx.slots {
            let g = group_of(c.slot);
            let slots = groups.entry(g).or_insert_with(|| {
                order.push(g);
                vec![]
            });
            if !self.settled.contains(&c.slot) {
                slots.push(c.slot);
            }
        }
        self.quiet
            .retain(|slot, (from, d)| groups.contains_key(&group_of(*slot)) && good(*from, *d));
        // meshes of groups that are out of sight
        let gone: Vec<Cell> = self
            .groups
            .keys()
            .filter(|g| !groups.contains_key(g))
            .cloned()
            .collect();
        for g in gone {
            let ids: Vec<u64> = self
                .groups
                .remove(&g)
                .iter()
                .flat_map(|s| s.ids())
                .collect();
            for id in ids {
                self.remove(id, ctx.events);
            }
            self.draws_dirty = true;
        }
        self.queue = order
            .into_iter()
            .rev()
            .filter_map(|group| {
                let slots = groups.remove(&group)?;
                let quiet = |s: &Cell| self.quiet.contains_key(s);
                let made = self.groups.get(&group).and_then(|s| s.latest());
                let Some(made) = made else {
                    return (!slots.iter().all(quiet)).then_some(Job {
                        group,
                        slots,
                        unless: None,
                    });
                };
                if !good(made.from, MARGIN) || made.slots.iter().any(|s| self.settled.contains(s)) {
                    return Some(Job {
                        group,
                        slots,
                        unless: None,
                    });
                }
                let new: Vec<Cell> = slots
                    .iter()
                    .filter(|s| !made.slots.contains(s) && !quiet(s))
                    .cloned()
                    .collect();
                (!new.is_empty()).then_some(Job {
                    group,
                    slots,
                    unless: Some(new),
                })
            })
            .collect();
        // forget the places nothing refers to any more
        let mut used: HashSet<u32> = self.quiet.values().map(|q| q.0).collect();
        for s in self.groups.values() {
            let made = s.shown.iter().chain(s.coming.iter());
            used.extend(made.map(|x| x.1.from));
        }
        used.insert(self.now);
        self.stood.retain(|k, _| used.contains(k));
    }

    /// Work off the queue of groups, nearest first.
    fn make_far(&mut self, ctx: &mut Ctx) {
        let Some(here) = self.stood.get(&self.now).copied() else {
            return;
        };
        // one group is a few milliseconds for one thread
        let threads = match ctx.params.mesh_workers {
            0 => rayon::current_num_threads(),
            n => n,
        };
        let t0 = Instant::now();
        while !self.queue.is_empty() && t0.elapsed().as_secs_f64() < FAR_TIME {
            let from = self.queue.len().saturating_sub(threads);
            let batch = self.queue.split_off(from);
            let mesher = FarMesher {
                params: ctx.params,
                solids: ctx.solids,
                quiet: &self.quiet,
                here,
            };
            let done: Vec<Done> = batch.par_iter().map(|job| mesher.run(job)).collect();
            for done in done {
                let now = self.now;
                let unseen = done.unseen.into_iter();
                self.quiet
                    .extend(unseen.map(|(slot, good)| (slot, (now, good))));
                let Some(data) = done.mesh else {
                    continue;
                };
                let gone = if done.seen.is_empty() {
                    let old = self.groups.remove(&done.group);
                    old.iter().flat_map(|s| s.ids()).collect()
                } else {
                    let owner = Owner::Group(done.group);
                    let mesh = self.send(ctx, owner, here.cell, data, done.nearest);
                    let made = Made {
                        from: now,
                        slots: done.seen,
                    };
                    Self::put(self.groups.entry(done.group).or_default(), (mesh, made))
                };
                for id in gone {
                    self.remove(id, ctx.events);
                }
                self.draws_dirty = true;
            }
            if self.queue.is_empty() {
                // pieces may wait for a far mesh that turned out empty
                self.pieces_dirty = true;
            }
        }
    }
}

/// Cells whose surroundings were searched for trees that edits may have touched.
#[derive(Default)]
pub struct Suspects {
    cells: HashSet<Cell>,
    /// Trees that have to be generated in full to find out.
    pub slots: HashSet<Cell>,
}

impl Suspects {
    pub fn clear(&mut self) {
        *self = Suspects::default();
    }
    /// Every tree that is not in `known` and could reach what `op` changed.
    pub fn add(&mut self, params: &WorldParams, known: &HashMap<Cell, Arc<Solid>>, op: &EditOp) {
        if params.test.is_whole() || !self.cells.insert(op.cell) {
            return;
        }
        // from the middle of the cell, any op in it is within 0.8
        let reach = crate::params::SOLID_REACH + 0.6 + 0.8 + op.radius.max(0.1);
        let found = crate::visibility::rooted_within(params, op.cell, &to_h(0.5, 0.5, 1.4), reach);
        self.slots.extend(
            found
                .iter()
                .map(|c| c.slot)
                .filter(|s| !known.contains_key(s)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edits::EditMode;
    use crate::solid::spawn_slot;
    use crate::stream::{Cmd, FakeFront, Streamer};

    /// A camera above the thickest branch of the first tree, a front end with a slow
    /// graphics card, and what the two agree is on screen.
    struct Trip {
        s: Streamer,
        front: FakeFront,
        acks: Vec<u64>,
        cell: Cell,
        p: V4,
        up: V4,
        has: HashSet<u64>,
        draws: Vec<Draw>,
        /// What stays behind and has to be kept loaded, and the last physics snapshot.
        others: Vec<Position>,
        snap: Option<Arc<crate::stream::Snapshot>>,
    }

    impl Trip {
        fn new(params: WorldParams, uploads: usize) -> Trip {
            let t = generate(&params, spawn_slot());
            let cap = *t.caps.iter().max_by(|a, b| a.r0.total_cmp(&b.r0)).unwrap();
            let p0 = exp_map(&cap.a, &cap.n0, cap.r0 + 0.02);
            let (cell, m) = locate(spawn_slot(), &p0);
            Trip {
                s: Streamer::new(params),
                front: FakeFront::new(uploads),
                acks: vec![],
                cell,
                p: m.apply(&p0),
                up: m.apply(&scale(&toward(&p0, &cap.a), -1.0)),
                has: HashSet::new(),
                draws: vec![],
                others: vec![],
                snap: None,
            }
        }
        /// Go `by` (R) away from the branch, or back.
        fn go(&mut self, by: f64) {
            let q = exp_map(&self.p, &self.up, by);
            let up = lin(&self.p, by.sinh(), &self.up, by.cosh());
            let (cell, m) = locate(self.cell, &q);
            (self.cell, self.p) = (cell, m.apply(&q));
            self.up = snorm(&tangent_at(&self.p, &m.apply(&up)));
        }
        fn frame(&mut self) {
            self.s.handle(Cmd::Pos {
                cell: self.cell,
                p: self.p,
                speed_m_s: 0.0,
                others: self.others.clone(),
            });
            self.s.handle(Cmd::Uploaded(std::mem::take(&mut self.acks)));
            let mut out = self.s.step();
            self.snap = out.snapshot.take().or(self.snap.take());
            for e in &out.events {
                if let MeshEvent::Remove { id } = e {
                    self.has.remove(id);
                }
            }
            self.draws = out.draws.unwrap_or(std::mem::take(&mut self.draws));
            self.acks = self.front.frame(out.events);
            self.has.extend(&self.acks);
        }
        fn settle(&mut self) {
            let end = Instant::now() + std::time::Duration::from_secs(60);
            for f in 0.. {
                self.frame();
                if f > 5 && self.s.tubes.settled() {
                    return;
                }
                assert!(Instant::now() < end, "the trees were never finished");
            }
        }
        /// The trees that something on screen shows.
        fn trees_on_screen(&self) -> HashSet<Cell> {
            let drawn: HashSet<u64> = self.draws.iter().map(|d| d.id).collect();
            let on = |m: &Mesh| {
                m.id.is_some_and(|id| drawn.contains(&id) && self.has.contains(&id))
            };
            let t = &self.s.tubes;
            let mut trees = HashSet::new();
            for (k, s) in &t.pieces {
                trees.extend(s.shown.iter().filter(|s| on(&s.0)).map(|_| k.0));
            }
            for s in t.groups.values() {
                let shown = s.shown.iter().filter(|s| on(&s.0));
                trees.extend(shown.flat_map(|s| s.1.slots.clone()));
            }
            trees
        }
    }

    /// Coarse terrain, quick to make: these tests are about trees.
    fn params(view: f64) -> WorldParams {
        WorldParams {
            view,
            voxel_range: 0.15,
            voxel_m: 32.0,
            ..WorldParams::default()
        }
    }

    /// Farther views show more trees, for about as many triangles as 4 R took before.
    #[test]
    fn a_farther_view_shows_farther_trees() {
        let mut far = vec![];
        for view in [4.0, 5.5] {
            let mut t = Trip::new(params(view), 10_000);
            t.settle();
            let trees = t.trees_on_screen();
            let d = |slot: &Cell| t.s.tubes_distance(*slot);
            far.push(trees.iter().filter(|s| d(s) > 6.5).count());
            let (tris, meshes) = t.s.tubes.count();
            eprintln!(
                "ZZ {view}: {tris} tris {meshes} meshes, {} pieces {} groups",
                t.s.tubes.pieces.len(),
                t.s.tubes.groups.len()
            );
            assert!(tris < 2_000_000, "{tris} triangles at {view} R");
            assert!(meshes < 2000, "{meshes} meshes at {view} R");
        }
        assert!(far[1] > 10 * far[0].max(10), "far trees: {far:?}");
    }

    /// Going away and coming back, a tree that was on screen stays there as long as
    /// anything of it can be seen, however slowly meshes arrive.
    #[test]
    fn trees_never_blink_while_their_detail_changes() {
        let mut t = Trip::new(params(4.0), 10_000);
        t.settle();
        t.front = FakeFront::new(12);
        let mut before = t.trees_on_screen();
        assert!(before.len() > 100, "{} trees", before.len());
        let lately = |t: &Trip, s: &Cell| t.s.tubes_distance(*s) < 3.5;
        for step in 0..160 {
            t.go(if step < 80 { 0.02 } else { -0.02 });
            t.frame();
            let now = t.trees_on_screen();
            for s in before.difference(&now) {
                assert!(
                    !lately(&t, s),
                    "tree {s:?} at {:.2} R vanished in step {step}",
                    t.s.tubes_distance(*s)
                );
            }
            before = now;
        }
    }

    /// Whatever level of detail a mesh has, it stays as close to the full one as that
    /// level promises.
    #[test]
    fn coarse_meshes_stay_close_to_the_tree() {
        let params = WorldParams::default();
        let t = generate(&params, spawn_slot());
        for (level, tol) in [(1u8, 0.5f64), (4, 2.0), (7, 3.5)].map(|(l, d)| (l, 0.001 * d.sinh()))
        {
            let (mut full, mut coarse) = (0, 0);
            for pc in &t.pieces {
                let m = piece_at_level(&t, pc, true, level, params.detail, 1.0);
                full += piece_at_level(&t, pc, true, FULL, params.detail, 1.0).tris();
                coarse += m.tris();
                let back = chart_map(pc.chunk, t.slot);
                // tubes: every vertex is near the surface of some branch
                for (v, _) in m.pos.iter().zip(&m.ex).filter(|x| x.1[2] == 0.0).step_by(7) {
                    let q = hnorm(&back.apply(&v.map(|x| x as f64)));
                    let d = t
                        .caps
                        .iter()
                        .map(|c| c.sdf(&q))
                        .fold(f64::INFINITY, f64::min);
                    assert!(
                        d < 1.2 * tol + 1e-3,
                        "level {level}: {d} off, {tol} allowed"
                    );
                }
            }
            assert!(coarse > 0, "nothing left at level {level}");
            assert!(
                coarse < full && (level < 4 || coarse * 2 < full),
                "level {level}: {coarse} of {full} triangles"
            );
        }
    }

    /// Moving a little to and fro across the edge of a level changes nothing.
    #[test]
    fn levels_do_not_flicker() {
        for edge in [0.5, 1.0, 2.5] {
            let mut now = Some(level_at(edge - 0.01, None));
            let first = now;
            for i in 0..10 {
                let d = edge + if i % 2 == 0 { 0.05 } else { -0.05 };
                now = Some(level_at(d, now));
                assert_eq!(now, first, "at {edge}");
            }
            assert!(level_at(edge + 0.3, now) > now.unwrap());
        }
    }

    /// A save with a dig far from where you are: once you can see the place, its tree is
    /// drawn with the hole and without the bark that would cover it.
    #[test]
    fn far_digs_from_a_save_are_found() {
        let p = params(3.0);
        let t = generate(&p, spawn_slot());
        let cap = *t.caps.iter().max_by(|a, b| a.r0.total_cmp(&b.r0)).unwrap();
        let (ec, em) = locate(spawn_slot(), &exp_map(&cap.a, &cap.n0, cap.r0));
        let at = em.apply(&exp_map(&cap.a, &cap.n0, cap.r0));
        let mut trip = Trip::new(p, 10_000);
        trip.go(2.2);
        let dig = EditOp::ball(ec, at, 0.01, EditMode::Dig);
        trip.s.handle(Cmd::SetEdits(vec![dig]));
        trip.settle();
        let dug = trip.s.dug_pieces();
        assert!(!dug.is_empty(), "the dug tree was not found");
        for k in dug {
            if let Some((_, look)) = trip.s.tubes.pieces.get(&k).and_then(|s| s.shown.as_ref()) {
                assert!(!look.bark, "a dug piece still has its bark");
            }
            assert!(trip.s.tubes.near.contains(&k.0));
        }
    }

    /// However far off a dug branch is, something of it is drawn: terrain takes the place
    /// of its bark all the way to the view distance.
    #[test]
    fn a_dug_branch_is_there_from_afar() {
        let p = WorldParams {
            voxel_m: 20.0,
            ..params(5.5)
        };
        let t = generate(&p, spawn_slot());
        let cap = *t.caps.iter().max_by(|a, b| a.r0.total_cmp(&b.r0)).unwrap();
        let (ec, em) = locate(spawn_slot(), &exp_map(&cap.a, &cap.n0, cap.r0));
        let at = em.apply(&exp_map(&cap.a, &cap.n0, cap.r0));
        let mut trip = Trip::new(p, 10_000);
        let dig = EditOp::ball(ec, at, 0.001, EditMode::Dig);
        trip.s.handle(Cmd::SetEdits(vec![dig]));
        for by in [2.0, 2.6] {
            trip.go(by);
            trip.settle();
            while !trip.s.settled() {
                trip.frame();
            }
            let cells = trip.s.edited_cells();
            assert!(!cells.is_empty());
            let (vox, _) = trip.s.terrain.draws();
            let there = vox.iter().filter(|v| cells.contains(&v.1)).count();
            assert!(there > 0, "{by} R further off there is nothing of it");
        }
    }

    /// A body or a creature left behind keeps the trees around it loaded, and not every
    /// tree between here and there.
    #[test]
    fn someone_left_behind_loads_only_what_is_around_them() {
        let mut trip = Trip::new(params(3.0), 10_000);
        trip.settle();
        let alone = trip.s.trees_wanted();
        let left = Position::new(trip.cell, trip.p);
        trip.others = vec![left];
        trip.go(2.2);
        trip.frame();
        let n = trip.s.trees_wanted();
        assert!(
            n < 3 * alone + 500,
            "{n} trees wanted, {alone} without them"
        );
        trip.settle();
        let snap = trip.snap.as_ref().expect("a snapshot");
        assert!(snap.complete);
        assert!(snap.fields.contains_key(&left.cell));
        // the branch they stand on still pulls at them
        let here = left.in_chart(snap.center);
        let near = |c: &crate::solid::Capsule| c.sdf(&here) < 0.1;
        assert!(snap.gravity.iter().any(near), "nothing holds them");
        // going round them matters as much as going away
        let round = locate(left.cell, &exp_map(&left.p, &trip.up, -0.5));
        let q = round.1.apply(&exp_map(&left.p, &trip.up, -0.5));
        trip.others = vec![Position::new(round.0, q)];
        trip.frame();
        assert!(trip.s.chosen_for(&trip.others), "chosen for the old place");
    }

    /// A new view distance or preset replaces the meshes, and none is left over.
    #[test]
    fn a_new_setting_replaces_every_mesh() {
        let mut t = Trip::new(params(4.0), 10_000);
        t.settle();
        let fine = t.s.tubes.count().0;
        t.s.handle(Cmd::SetParams(WorldParams {
            detail: 0.004,
            ..params(4.0)
        }));
        t.settle();
        let coarse = t.s.tubes.count().0;
        // what is next to you is in full detail, whatever the setting
        assert!(coarse * 3 < fine * 2, "{coarse} triangles, {fine} before");
        // every mesh the front end holds is one the streamer still knows
        let known: HashSet<u64> = t.s.known_meshes();
        let lost: Vec<_> = t.has.difference(&known).collect();
        assert!(lost.is_empty(), "{} meshes were never removed", lost.len());
    }
}
