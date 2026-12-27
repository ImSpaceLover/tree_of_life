//! Trees as they are drawn where there is no voxel terrain: which meshes there are, how
//! fine each one is, and when one replaces another.
//!
//! * **Near trees** (any part within [`PIECES_WITHIN`], and those with holes to be seen) are
//!   drawn piece by piece, each piece at its own level of detail.
//! * **Far trees** are drawn a group at a time: neighbouring slots share one mesh, made for
//!   where the viewer stands and in the chart of that cell, so it is most exact when seen
//!   from there. Only the sides that face the viewer are in it. Trees nobody has been near
//!   are grown for it and forgotten again, but for their fruits.
//! * **Nearest first**, near trees within a time budget per round and far ones on threads of
//!   their own, so the rest of the streamer goes on: a dig can't wait for a giant tree.
//! * **No holes.** A mesh stays until what replaces it has been uploaded.

use crate::cuts::{Cuts, Gap, Stretch};
use crate::edits::EditOp;
use crate::frame::Position;
use crate::helpers::Helpers;
use crate::lod::*;
use crate::lorentz::*;
use crate::mesh::MeshData;
use crate::params::WorldParams;
use crate::solid::Solid;
use crate::stream::{outline, Draw, MeshEvent, MeshKind, Order, Outlines};
use crate::testworld::TestWorld;
use crate::tiling::*;
use crate::tree::{generate, Fruits};
use crate::visibility::SlotCand;
use h3_space::cull::Ball;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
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
/// The same for the pieces around the viewer.
const NEAR_MARGIN: f64 = 0.15;
/// Far trees are looked over each time the viewer has moved this far (R).
const LOOK_EVERY: f64 = 0.1;
/// Slots per side of a group: `1 << GROUP`.
const GROUP: u32 = 3;
/// Time for near meshes per round (s).
const PIECES_TIME: f64 = 0.02;
/// Faster than this (m/s) you pass what is near too soon for all its detail.
const PASSING: f64 = 100.0;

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
#[derive(Clone, Debug)]
struct Look {
    level: u8,
    /// `WorldParams::detail` it was made with.
    detail: f64,
    /// Where limbs were dug or built on, the terrain draws them.
    left_out: Vec<Gap>,
    /// Where it was looked at from.
    from: Position,
}

impl Look {
    /// How far (R) the viewer may move before it has to be made again.
    fn margin(&self) -> f64 {
        if self.level < FACING {
            NEAR_MARGIN
        } else {
            MARGIN
        }
    }
    /// Whether a piece drawn like this will do where `new` is wanted.
    fn will_do(&self, new: &Look) -> bool {
        self.detail == new.detail
            && self.left_out == new.left_out
            && self.margin() == new.margin()
            && (self.level == new.level || new.level >= FACING)
            && self.from.dist(&new.from) < new.margin()
    }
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
    /// Where the viewer was (an index into `Tubes::stood`).
    from: u32,
    /// None: the mesh there is stays.
    mesh: Option<MeshData>,
    seen: Vec<Cell>,
    /// Trees with nothing to be seen, and how far one can move before that changes.
    unseen: Vec<(Cell, f64)>,
    /// Fruits that nobody knew.
    fruits: Vec<(Cell, Arc<Fruits>)>,
}

/// A [`Job`] and all it needs to know, so that any thread can do it.
struct Task {
    job: Job,
    params: Arc<WorldParams>,
    here: Position,
    from: u32,
    /// Those of its trees that are known in full, those whose fruits are known, and those
    /// with nothing to be seen.
    solids: HashMap<Cell, Arc<Solid>>,
    fruits: HashMap<Cell, Arc<Fruits>>,
    quiet: HashSet<Cell>,
}

impl Task {
    /// Add a tree to `m`. If its fruits have to be known for that, they are now, and go
    /// into `new` too.
    fn tree(&self, m: &mut MeshData, slot: Cell, new: &mut Vec<(Cell, Arc<Fruits>)>) -> Drawn {
        let v = Viewer {
            at: self.here.in_chart(slot),
            detail: self.params.detail,
            sight: self.params.sight(),
            margin: MARGIN,
        };
        let map = chart_map(slot, self.here.cell);
        if let Some(t) = self.solids.get(&slot) {
            return far_solid(m, &map, t, &v);
        }
        if self.params.test != TestWorld::Default {
            return far_solid(m, &map, &generate(&self.params, slot), &v);
        }
        let found = new.iter().find(|x| x.0 == slot).map(|x| &x.1);
        let fruits = self.fruits.get(&slot).or(found).cloned();
        let drawn = far_growth(m, &map, &self.params, slot, fruits.as_deref(), &v);
        if !drawn.bare {
            return drawn;
        }
        let fruits = Arc::new(Fruits::of(&self.params, slot));
        new.push((slot, fruits.clone()));
        far_growth(m, &map, &self.params, slot, Some(&fruits), &v)
    }

    fn run(&self) -> Done {
        let mut done = Done {
            group: self.job.group,
            from: self.from,
            mesh: None,
            seen: vec![],
            unseen: vec![],
            fruits: vec![],
        };
        if let Some(new) = &self.job.unless {
            let mut scratch = MeshData::default();
            for &slot in new {
                let drawn = self.tree(&mut scratch, slot, &mut done.fruits);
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
        for &slot in self.job.slots.iter().filter(|s| !self.quiet.contains(s)) {
            let drawn = self.tree(&mut m, slot, &mut done.fruits);
            if !drawn.any {
                done.unseen.push((slot, drawn.good_for));
                continue;
            }
            done.seen.push(slot);
        }
        done.mesh = Some(m);
        done
    }
}

/// Tasks nobody has begun, and how many threads work on them.
type Todo = Arc<Mutex<(VecDeque<Task>, usize)>>;

/// Far meshes that other threads are making. What a dropped one was still waiting for goes
/// nowhere.
struct Making {
    /// The groups, and where the viewer was.
    groups: HashMap<Cell, u32>,
    todo: Todo,
    tx: Sender<Done>,
    rx: Receiver<Done>,
}

impl Default for Making {
    fn default() -> Self {
        let (tx, rx) = channel();
        Making {
            groups: HashMap::new(),
            todo: Default::default(),
            tx,
            rx,
        }
    }
}

impl Drop for Making {
    fn drop(&mut self) {
        if let Ok(mut todo) = self.todo.lock() {
            todo.0.clear();
        }
    }
}

impl Making {
    /// Have `task` done by one of at most `threads` `helpers`, after those before it.
    fn begin(&mut self, task: Task, threads: usize, helpers: &mut Helpers) {
        self.groups.insert(task.job.group, task.from);
        let mut todo = self.todo.lock().unwrap();
        todo.0.push_back(task);
        if todo.1 >= threads {
            return;
        }
        todo.1 += 1;
        let (tx, todo) = (self.tx.clone(), self.todo.clone());
        helpers.run(move || loop {
            let next = {
                let mut todo = todo.lock().unwrap();
                let next = todo.0.pop_front();
                todo.1 -= next.is_none() as usize;
                next
            };
            let Some(task) = next else { return };
            // nobody may want it any more; then there is nothing after it either
            let _ = tx.send(task.run());
        });
    }
}

/// What the trees need from the streamer for one round.
pub struct Ctx<'a> {
    pub params: &'a WorldParams,
    pub cell: Cell,
    pub p: V4,
    pub speed_m_s: f64,
    /// Whole trees around the viewer, nearest first.
    pub near: &'a [SlotCand],
    /// Every tree that may be seen, nearest first.
    pub slots: &'a [SlotCand],
    pub solids: &'a HashMap<Cell, Arc<Solid>>,
    pub cuts: &'a Cuts,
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
    /// Those of the far trees that are near enough for them to be seen.
    fruits: HashMap<Cell, Arc<Fruits>>,
    /// Places far trees were looked at from.
    stood: HashMap<u32, Position>,
    now: u32,
    /// Groups to look at, farthest first.
    queue: Vec<Job>,
    making: Making,
    owners: HashMap<u64, Owner>,
    pieces_dirty: bool,
    pieces_from: Option<Position>,
    far_from: Option<Position>,
    draws_dirty: bool,
    /// The threads that make far meshes. After `making`, which ends their work when it goes.
    helpers: Helpers,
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
            helpers: std::mem::take(&mut self.helpers),
            ..Default::default()
        };
    }

    /// The trees around changed: look at everything again.
    pub fn look_again(&mut self) {
        self.pieces_dirty = true;
        self.far_from = None;
    }

    /// Some limbs are to be left out, or to be drawn again.
    pub fn cuts_changed(&mut self) {
        self.pieces_dirty = true;
    }

    /// Whether what is on screen has this stretch of limb, as far as it can be seen.
    pub fn whole(&self, slot: Cell, piece: usize, stretch: Stretch) -> bool {
        self.pieces.get(&(slot, piece)).is_none_or(|s| {
            let cut = |x: &(Mesh, Look)| x.1.left_out.iter().any(|g| g.stretch == stretch);
            s.shown.as_ref().is_some_and(|x| !cut(x))
        })
    }

    /// The view distance or the level of detail changed: make everything again.
    pub fn remake(&mut self) {
        self.stood.clear();
        self.quiet.clear();
        self.queue.clear();
        self.making = Making::default();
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
            && self.making.groups.is_empty()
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

    /// Announce a new mesh for `owner`, in the chart of `cell`.
    fn send(&mut self, ctx: &mut Ctx, owner: Owner, cell: Cell, data: MeshData) -> Mesh {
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
            order: Order::Near(cell),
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
        let here = Position::new(ctx.cell, ctx.p);
        let sight = ctx.params.sight();
        let mut near = HashSet::new();
        let mut want: Vec<(PieceKey, f64)> = vec![];
        for c in ctx.near {
            let Some(t) = ctx.solids.get(&c.slot) else {
                continue;
            };
            let from = here.in_chart(c.slot);
            let d: Vec<f64> = t
                .pieces
                .iter()
                .map(|pc| hdist(&from, &pc.around.0) - pc.around.1)
                .collect();
            let slack = if self.near.contains(&c.slot) {
                PIECES_SLACK
            } else {
                0.0
            };
            let close = d.iter().any(|d| *d < PIECES_WITHIN + slack)
                && t.comes_within(PIECES_WITHIN + slack, &from);
            if close || ctx.cuts.on(c.slot) {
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
                let level = match level_at(d, now.map(|n| n.level)) {
                    // there is no time to make it, nor to look at it
                    FULL if ctx.speed_m_s > PASSING && now.is_none_or(|n| n.level != FULL) => 1,
                    n => n,
                };
                let look = Look {
                    level,
                    detail: ctx.params.detail,
                    left_out: ctx.cuts.left_out(k.0, k.1),
                    from: here,
                };
                (!now.is_some_and(|n| n.will_do(&look))).then_some((k, d, look))
            })
            .collect();
        let t0 = Instant::now();
        for batch in missing.chunks(rayon::current_num_threads().max(2)) {
            if t0.elapsed().as_secs_f64() > PIECES_TIME {
                self.pieces_dirty = true;
                break;
            }
            let solids = ctx.solids;
            let meshes: Vec<MeshData> = batch
                .par_iter()
                .map(|((slot, pi), _, look)| {
                    let (t, slot) = (&solids[slot], *slot);
                    let pc = &t.pieces[*pi];
                    let v = Viewer {
                        at: here.in_chart(slot),
                        detail: look.detail,
                        sight,
                        margin: look.margin(),
                    };
                    let mut m = piece_seen(t, pc, &look.left_out, look.level, TUBE_SCALE, &v);
                    t.shine.light(&mut m, &pc.map, 0);
                    m.parts = Ball::around(&m.pos).into_iter().collect();
                    m
                })
                .collect();
            for ((k, _, look), data) in batch.iter().zip(meshes) {
                let (k, look) = (*k, look.clone());
                let chunk = ctx.solids[&k.0].pieces[k.1].chunk;
                let mesh = self.send(ctx, Owner::Piece(k), chunk, data);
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
        let here_groups: HashSet<Cell> = groups.keys().cloned().collect();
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
        self.fruits
            .retain(|s, _| here_groups.contains(&group_of(*s)));
        // forget the places nothing refers to any more
        let mut used: HashSet<u32> = self.quiet.values().map(|q| q.0).collect();
        for s in self.groups.values() {
            let made = s.shown.iter().chain(s.coming.iter());
            used.extend(made.map(|x| x.1.from));
        }
        used.insert(self.now);
        used.extend(self.making.groups.values());
        self.stood.retain(|k, _| used.contains(k));
    }

    /// Take the far meshes that are done, and have the nearest missing ones made.
    fn make_far(&mut self, ctx: &mut Ctx) {
        let Some(here) = self.stood.get(&self.now).copied() else {
            return;
        };
        let mut came = false;
        while let Ok(done) = self.making.rx.try_recv() {
            came = true;
            self.making.groups.remove(&done.group);
            if done.from != self.now {
                // the queue doesn't know about it
                self.far_from = None;
            }
            self.take_far(ctx, done);
        }
        // one core stays free for everything else
        let threads = match ctx.params.mesh_workers {
            0 => rayon::current_num_threads(),
            n => n,
        };
        let threads = threads.saturating_sub(1).max(1);
        let params = Arc::new(ctx.params.clone());
        while self.making.groups.len() < 3 * threads {
            let busy = |j: &Job| self.making.groups.contains_key(&j.group);
            let Some(next) = self.queue.iter().rposition(|j| !busy(j)) else {
                break;
            };
            let job = self.queue.remove(next);
            fn pick<T: Clone>(all: &HashMap<Cell, T>, job: &Job) -> HashMap<Cell, T> {
                let slots = job.slots.iter();
                slots
                    .filter_map(|s| Some((*s, all.get(s)?.clone())))
                    .collect()
            }
            let task = Task {
                params: params.clone(),
                here,
                from: self.now,
                solids: pick(ctx.solids, &job),
                fruits: pick(&self.fruits, &job),
                quiet: pick(&self.quiet, &job).into_keys().collect(),
                job,
            };
            self.making.begin(task, threads, &mut self.helpers);
        }
        if came && self.queue.is_empty() && self.making.groups.is_empty() {
            // pieces may wait for a far mesh that turned out empty
            self.pieces_dirty = true;
        }
    }

    fn take_far(&mut self, ctx: &mut Ctx, done: Done) {
        self.fruits.extend(done.fruits);
        let unseen = done.unseen.into_iter();
        self.quiet
            .extend(unseen.map(|(slot, good)| (slot, (done.from, good))));
        let (Some(data), Some(here)) = (done.mesh, self.stood.get(&done.from)) else {
            return;
        };
        let cell = here.cell;
        let gone: Vec<u64> = if done.seen.is_empty() {
            let old = self.groups.remove(&done.group);
            old.iter().flat_map(|s| s.ids()).collect()
        } else {
            let owner = Owner::Group(done.group);
            let mesh = self.send(ctx, owner, cell, data);
            let made = Made {
                from: done.from,
                slots: done.seen,
            };
            Self::put(self.groups.entry(done.group).or_default(), (mesh, made))
        };
        for id in gone {
            self.remove(id, ctx.events);
        }
        self.draws_dirty = true;
    }
}

/// Where edits were made, and which trees they may have touched.
#[derive(Default)]
pub struct Suspects {
    /// The cells they are in: a ball around each.
    places: Vec<(Position, f64)>,
    cells: HashSet<Cell>,
    /// Up to which place each tree was looked at, and whether it was near one.
    looked: HashMap<Cell, (usize, bool)>,
}

impl Suspects {
    pub fn clear(&mut self) {
        *self = Suspects::default();
    }
    pub fn add(&mut self, op: &EditOp) {
        if self.cells.insert(op.cell) {
            // from the middle of the cell, any op in it is within 0.8
            let mid = Position::new(op.cell, to_h(0.5, 0.5, 1.4));
            self.places.push((mid, 0.8 + op.radius.max(0.1)));
        }
    }
    /// This tree is there, so it is known what the edits did to it.
    pub fn cleared(&mut self, slot: Cell) {
        self.looked.insert(slot, (self.places.len(), false));
    }
    /// Which of these trees have to be generated in full to find out if an edit touched
    /// them: those that come near one. Only where a tree could is its outline looked at.
    pub fn among(
        &mut self,
        params: &WorldParams,
        outlines: &mut Outlines,
        slots: &[Cell],
    ) -> HashSet<Cell> {
        if params.test.is_whole() || self.places.is_empty() {
            return HashSet::new();
        }
        let mut near: Vec<(Cell, Vec<usize>)> = vec![];
        for s in slots {
            let look = self.looked.entry(*s).or_insert((0, false));
            let from = std::mem::replace(&mut look.0, self.places.len());
            if look.1 || from == self.places.len() {
                continue;
            }
            let root = Position::new(*s, crate::tree::seed_of(params, *s).0);
            let most = crate::params::SOLID_REACH + 0.6;
            let could = |&i: &usize| self.places[i].0.dist(&root) < most + self.places[i].1;
            let could: Vec<usize> = (from..self.places.len()).filter(could).collect();
            if !could.is_empty() {
                near.push((*s, could));
            }
        }
        outline(params, outlines, &near.iter().map(|n| n.0).collect());
        for (s, places) in near {
            let comes =
                |i: &usize| outlines[&s].comes_within(self.places[*i].1, &self.places[*i].0);
            if places.iter().any(comes) {
                self.looked.insert(s, (self.places.len(), true));
            }
        }
        let touched = |s: &&Cell| self.looked[*s].1;
        slots.iter().filter(touched).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edits::EditMode;
    use crate::solid::{self, spawn_slot, BallKind};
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
            self.acks = self.front.frame(out.events, self.s.here());
            self.has.extend(&self.acks);
        }
        fn settle(&mut self) {
            let end = Instant::now() + std::time::Duration::from_secs(60);
            for f in 0.. {
                self.frame();
                let grown = self.s.missing().is_empty();
                if f > 5 && grown && self.s.tubes.settled() && self.s.cuts.settled() {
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
            assert!(tris < 2_000_000, "{tris} triangles at {view} R");
            assert!(meshes < 2000, "{meshes} meshes at {view} R");
        }
        assert!(far[1] > 10 + 2 * far[0], "far trees: {far:?}");
    }

    /// Going away and coming back, a tree that was on screen stays there as long as
    /// anything of it can be seen, however slowly meshes arrive.
    #[test]
    fn trees_never_blink_while_their_detail_changes() {
        let mut t = Trip::new(params(5.0), 10_000);
        t.settle();
        t.front = FakeFront::new(12);
        let mut before = t.trees_on_screen();
        assert!(before.len() > 10, "{} trees", before.len());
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

    /// However coarse the pieces of a tree are, they stay as close to it as it can be seen,
    /// and the farther you are, the fewer triangles they have.
    #[test]
    fn coarse_meshes_stay_close_to_the_tree() {
        let params = WorldParams::default();
        let t = generate(&params, spawn_slot());
        let full: usize = (t.pieces.iter())
            .map(|pc| crate::mesh::mesh_piece(&t, pc, &pc.runs, true, 1.0).tris())
            .sum();
        let (trunk, up) = (&t.chains[0].pts[0], &t.chains[0].e1[0]);
        let on_bark = |b: &&solid::Ball| matches!(b.kind, BallKind::Burl | BallKind::Resin);
        let lumps: Vec<&solid::Ball> = t.balls.iter().filter(on_bark).collect();
        let mut before = full;
        for away in [0.3, 1.5, 3.0] {
            let at = exp_map(trunk, up, t.chains[0].rs[0] + away);
            let (mut tris, mut barks) = (0, 0);
            for pc in &t.pieces {
                let level = level_at(hdist(&at, &pc.around.0) - pc.around.1, None);
                let v = Viewer {
                    at,
                    detail: params.detail,
                    sight: params.sight(),
                    margin: if level < FACING { NEAR_MARGIN } else { MARGIN },
                };
                let m = piece_seen(&t, pc, &[], level, 1.0, &v);
                tris += m.tris();
                let back = chart_map(pc.chunk, t.slot);
                // every vertex is near the surface of some branch, or of a lump on one
                let bark = |e: &[f32; 5]| e[2] < 0.1;
                for (p, _) in m.pos.iter().zip(&m.ex).filter(|x| bark(x.1)).step_by(17) {
                    let q = hnorm(&back.apply(&p.map(|x| x as f64)));
                    let caps = t.caps.iter().map(|c| c.sdf(&q));
                    let lumps = lumps.iter().map(|b| hdist(&b.c, &q) - b.r);
                    let off = caps.chain(lumps).fold(f64::INFINITY, f64::min);
                    let tol = params.detail * hdist(&at, &q).sinh();
                    assert!(off < 1.2 * tol + 1e-3, "{off} off, {tol} allowed");
                    barks += 1;
                }
            }
            assert!(barks > 10, "no bark {away} R away");
            assert!(tris < before * 2 / 3, "{away} R away: {tris} of {before}");
            before = tris;
        }
    }

    /// A clump that is drawn from one side only is made again before anybody can look past
    /// its rim.
    #[test]
    fn one_sided_leaves_are_not_seen_from_behind() {
        let e = |i: usize| std::array::from_fn(|k| if k == i { 1.0 } else { 0.0 });
        for margin in [NEAR_MARGIN, MARGIN] {
            // the nearest there is, seen from as far away as you get before the next look
            let c = exp_map(&ORIGIN, &e(0), ONE_SIDE * margin);
            for i in 0..=36 {
                let a = i as f64 * std::f64::consts::TAU / 72.0;
                let eye = exp_map(&ORIGIN, &lin(&e(0), a.cos(), &e(1), a.sin()), margin + 0.03);
                let turned = mdot(&toward(&c, &ORIGIN), &toward(&c, &eye))
                    .clamp(-1.0, 1.0)
                    .acos();
                assert!(turned < 0.6, "margin {margin}: turned by {turned}");
            }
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

    /// A hole (R) in the branch you start above, and the capsule that it is in.
    fn hole(p: &WorldParams, radius: f64) -> EditOp {
        let t = generate(p, spawn_slot());
        let cap = *t.caps.iter().max_by(|a, b| a.r0.total_cmp(&b.r0)).unwrap();
        let at = exp_map(&cap.a, &cap.n0, cap.r0);
        let (cell, m) = locate(spawn_slot(), &at);
        EditOp::ball(cell, m.apply(&at), radius, EditMode::Dig)
    }

    /// Every stretch of limb with a hole is on screen: its tube or the ground there.
    /// Returns how many are ground, and how many there are.
    fn holes_on_screen(trip: &Trip) -> (usize, usize) {
        let drawn: HashSet<u64> = trip.draws.iter().map(|d| d.id).collect();
        let on = |id: &u64| drawn.contains(id) && trip.has.contains(id);
        let (tubes, terrain) = (&trip.s.tubes, &trip.s.terrain);
        let (mut ground, mut all) = (0, 0);
        for (slot, piece, stretch, balls) in trip.s.cuts.each() {
            all += 1;
            if tubes.whole(slot, piece, stretch) {
                assert!(trip.trees_on_screen().contains(&slot), "a tree is gone");
                continue;
            }
            // until its first mesh is there, the far one shows the piece
            if tubes.pieces[&(slot, piece)].shown.is_none() {
                let far = tubes.groups.values().filter_map(|s| s.shown.as_ref());
                let mut far = far.filter(|s| s.0.id.as_ref().is_some_and(on));
                assert!(far.any(|s| s.1.slots.contains(&slot)), "a piece is gone");
                continue;
            }
            ground += 1;
            let mut meshes = 0;
            let cells = balls
                .iter()
                .flat_map(|b| crate::field::cells_near(slot, &b.0, b.1));
            for c in cells {
                let there = terrain.shows(c).expect("the ground is not all there");
                assert!(there.iter().all(on), "a chunk is not on screen");
                meshes += there.len();
            }
            assert!(meshes > 0, "nothing is there");
        }
        (ground, all)
    }

    /// A save with a dig far from where you are: once you can see the place, there is the
    /// hole, and no bark that would cover it.
    #[test]
    fn far_digs_from_a_save_are_found() {
        let p = params(3.0);
        let dig = hole(&p, 0.01);
        let mut trip = Trip::new(p, 10_000);
        trip.go(1.0);
        trip.s.handle(Cmd::SetEdits(vec![dig]));
        trip.settle();
        let (ground, all) = holes_on_screen(&trip);
        assert!(all > 0, "the dug tree was not found");
        assert_eq!(ground, all, "a hole has bark over it");
    }

    /// Going away from a hole and coming back, the limb it is in is on screen in every
    /// frame, however slowly meshes arrive: as ground from where the terrain around you
    /// doesn't show the hole, and from where nobody could see it as a tube, with no ground
    /// left there.
    #[test]
    fn a_dug_limb_never_vanishes() {
        let p = params(4.0);
        let dig = hole(&p, 0.003);
        let mut trip = Trip::new(p, 10_000);
        trip.settle();
        trip.front = FakeFront::new(8);
        trip.s.handle(Cmd::Edit(0, dig));
        let mut on = vec![];
        for step in 0..160 {
            trip.go(if step < 80 { 0.012 } else { -0.012 });
            trip.frame();
            let (ground, all) = holes_on_screen(&trip);
            on.push(ground);
            if step == 20 || step == 79 {
                trip.settle();
                let now = holes_on_screen(&trip).0;
                assert_eq!(
                    now,
                    if step == 20 { all } else { 0 },
                    "of {all}, step {step}"
                );
                assert_eq!(trip.s.cuts.ground().is_empty(), now == 0);
            }
        }
        assert!(on[80..].iter().any(|n| *n > 0), "the hole never came back");
        trip.settle();
        assert_eq!(holes_on_screen(&trip).0, 0, "the terrain shows it");
    }

    /// Coming to a place that was dug long ago, with a slow computer: no limb is missing in
    /// any frame, neither the dug one nor those before it. A tube only goes once the ground
    /// is there to take its place.
    #[test]
    fn coming_to_an_old_hole_nothing_vanishes() {
        let p = params(4.0);
        let range = p.voxel_range;
        let dig = hole(&p, 0.01);
        let mut trip = Trip::new(p, 10_000);
        trip.go(2.0);
        trip.s.handle(Cmd::SetEdits(vec![dig]));
        trip.settle();
        assert_eq!(holes_on_screen(&trip).0, 0, "seen from too far away");
        trip.front = FakeFront::new(1);
        trip.s.terrain.slow_meshing(30);
        let mut on = 0;
        // then you wait there until you see it
        for step in 0..5000 {
            if step < 150 {
                trip.go(-0.01);
            } else if on > 0 {
                break;
            }
            trip.frame();
            on = on.max(holes_on_screen(&trip).0);
            // the shader hides tubes as far as this: there is ground only so far
            let hidden = trip.s.terrain.covered;
            assert!(
                hidden <= range,
                "tubes hidden to {hidden} R, ground to {range} R"
            );
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
        assert!(on > 0, "the hole never came");
    }

    /// One small hole is no reason to turn half a tree into ground.
    #[test]
    fn a_hole_costs_little() {
        let p = params(5.0);
        let dig = hole(&p, 0.0015);
        let mut trip = Trip::new(p, 10_000);
        trip.settle();
        let tris = |t: &Trip| t.s.terrain.draws().1 + t.s.tubes.count().0;
        let before = tris(&trip);
        trip.s.handle(Cmd::Edit(0, dig));
        trip.settle();
        let after = tris(&trip);
        assert!(
            after < before + before / 5,
            "{before} triangles, then {after}"
        );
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
