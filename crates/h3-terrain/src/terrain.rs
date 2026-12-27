//! Voxel terrain streaming: which chunks to build, in which order, and which to show.
//!
//! * **Chunks** are octree nodes inside each cell's chart (`voxel::NodeKey`), meshed
//!   with marching cubes at `CHUNK_N`³ cubes. Near you they are small and fine;
//!   farther away they are bigger and coarser, out to the voxel range.
//! * **Nearest first.** Meshing runs on this module's own worker threads, which take
//!   jobs from a queue that is re-sorted by distance every round, so the chunks
//!   closest to you are always built next, edited chunks included. Only a few jobs
//!   per worker are queued at a time, so the order keeps up as you move.
//! * **No holes.** A chunk's new mesh is drawn only once the front end has uploaded
//!   it; until then whatever covered that place before (the old mesh, a coarser
//!   parent or finer children) stays on screen.
//! * **Edits are local.** Like Astroneer and Deep Rock Galactic, a dig rebuilds only
//!   the chunks its shape touches (a handful), ahead of everything else, and they
//!   swap in together once all are ready, so neighbours never disagree at a seam.
//! * **Coverage.** `covered` is how far out every wanted chunk is on screen, so tube
//!   bark can be hidden inside that radius and shown beyond it.

use crate::field::{CellField, FieldIndex};
use crate::frame::Position;
use crate::lorentz::*;
use crate::mesh::MeshData;
use crate::solid::Solid;
use crate::stream::{MeshEvent, MeshKind, Order};
use crate::tiling::*;
use crate::voxel::{self, NodeJob, NodeKey, Undug, CHUNK_N};
use h3_space::cull::Ball;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Built chunk meshes kept for reuse after they leave the wanted set.
const CHUNK_CACHE: usize = 1500;
/// Chunks split while closer than this many times their size.
const SPLIT: f64 = 1.8;
/// For so many chunks the generated terrain is kept while you dig (0.3 MB each).
const UNDUG: usize = 64;
/// Jobs queued per worker; the rest wait in the scheduler, sorted by distance.
const QUEUE_PER_WORKER: usize = 3;
/// More versions of a chunk than one world ever has (see `Terrain::base`).
const WORLD: u64 = 1 << 32;
/// An edit's new chunks wait for each other before showing, but no longer than this for
/// the next one of them to arrive. Only for a mesh that got lost: on a slow, busy
/// computer more than a second between two of them is normal.
const BATCH_WAIT_S: f64 = 5.0;
/// One round counts for no more than this. When the game stands still for seconds, no
/// mesh could have been taken in, however long ago it was finished.
const ROUND_S: f64 = 0.1;
/// The chunks one or more recent edits changed: their new meshes are installed
/// together, so a dug hole never shows half old and half new.
struct Batch {
    /// Each chunk, and the mesh version it must reach (a newer one also does).
    need: HashMap<NodeKey, u64>,
    /// (cell, center, radius) of each edit in the batch.
    regions: Vec<(Cell, V4, f64)>,
    /// It is its turn, and its meshes are being made. Until then it takes more edits.
    started: bool,
    /// Seconds since the last of its meshes arrived, or its turn came.
    waited: f64,
}

pub struct Built {
    pub id: u64,
    pub version: u64,
    pub tris: usize,
    /// It lacks an edit its neighbours show, made while it was out of sight.
    stale: bool,
    last_used: u64,
}

struct Job {
    key: NodeKey,
    version: u64,
    job: NodeJob,
    undug: Option<Arc<Undug>>,
}

#[derive(Default)]
struct QueueState {
    /// Waiting jobs, farthest first, so `pop` takes the nearest.
    jobs: Vec<Job>,
    /// Workers meshing now, and how many may at once (0: all of them).
    active: usize,
    limit: usize,
    /// What every job takes on top (see `Terrain::slow_meshing`).
    slow: Duration,
    shutdown: bool,
}

struct Queue {
    state: Mutex<QueueState>,
    cv: Condvar,
}

/// What the terrain needs from the streamer for one round.
pub struct Ctx<'a> {
    pub index: &'a mut FieldIndex,
    pub solids: &'a HashMap<Cell, Arc<Solid>>,
    pub next_id: &'a mut u64,
    pub events: &'a mut Vec<MeshEvent>,
    pub tick: u64,
    /// Whether you see through what is clear.
    pub see_through: bool,
}

/// Ground that is to be there outside the voxel range as well, in one cell.
#[derive(Clone, Copy, Debug)]
pub struct Forced {
    pub cell: Cell,
    /// Within this distance of the viewer...
    pub range: f64,
    /// ...if it is in this ball (the cell's chart).
    pub ball: Option<(V4, f64)>,
}

impl Forced {
    /// Whether a chunk of its cell, at distance `d` from the viewer, belongs to it.
    fn wants(&self, n: &NodeKey, d: f64) -> bool {
        let near = |b: (V4, f64)| hdist(&n.center(), &b.0) < n.radius() + b.1;
        d < self.range && self.ball.is_none_or(near)
    }
}

/// The generated terrain in some chunks, the state of the world it is from
/// ([`FieldIndex::changes`]) and when it was last asked for.
type Kept = HashMap<NodeKey, (u64, u64, Arc<Undug>)>;

/// The generated terrain in `key`, to be kept while somebody digs there.
fn kept_undug(all: &mut Kept, key: &NodeKey, ctx: &Ctx) -> Arc<Undug> {
    let now = ctx.index.changes(voxel::owner_cells(key.cell));
    if all.len() >= UNDUG && !all.contains_key(key) {
        let oldest = all.iter().min_by_key(|(_, u)| u.1).map(|(k, _)| *k);
        oldest.and_then(|k| all.remove(&k));
    }
    let u = all.entry(*key).or_default();
    if u.0 != now {
        (u.0, u.2) = (now, Arc::default());
    }
    u.1 = ctx.tick;
    u.2.clone()
}

pub struct Terrain {
    queue: Arc<Queue>,
    workers: Vec<std::thread::JoinHandle<()>>,
    done: Receiver<(NodeKey, u64, MeshData)>,
    /// Meshes the front end has uploaded: they can be drawn.
    pub built: HashMap<NodeKey, Built>,
    /// Meshes sent to the front end, waiting for its upload confirmation.
    pub incoming: HashMap<NodeKey, Built>,
    incoming_ids: HashMap<u64, NodeKey>,
    /// Chunks queued or being meshed, with the version they are meshed at.
    pub pending: HashMap<NodeKey, u64>,
    /// What is on screen now.
    pub shown: HashSet<NodeKey>,
    /// Chunks wanted around the player, nearest first, and their distances (R).
    pub targets: Vec<NodeKey>,
    pub target_d: Vec<f64>,
    versions: HashMap<Cell, u64>,
    /// Added to every version: `WORLD` more for each world so far (see `clear`), and one
    /// more for each time all chunks of this one changed.
    base: u64,
    /// Per-chunk version bumps from local edits (added to the cell's version).
    key_versions: HashMap<NodeKey, u64>,
    /// At most two: the one waiting for its meshes, and the next one, which takes
    /// the edits made meanwhile (holding the dig button makes many), so a steady
    /// stream of edits still shows a step at a time instead of waiting forever.
    batches: VecDeque<Batch>,
    /// For the cells of the last selection: which chunks may have any surface, with the
    /// field that was found in. A dig changes that of its own cell and leaves the rest.
    surface: HashMap<Cell, (Arc<CellField>, HashMap<NodeKey, bool>)>,
    /// The chunks that were dug in last.
    undug: Kept,
    /// Uploaded meshes of batched chunks, waiting for the rest of their batch.
    held: HashMap<NodeKey, Built>,
    shown_dirty: bool,
    pub select_dirty: bool,
    selected_from: Option<(Cell, V4)>,
    selected_at: Instant,
    /// Whether the chunks have to be chosen again, for where the player is now.
    late: bool,
    /// Every wanted chunk closer than this (R) to `covered_from` is on screen.
    pub covered: f64,
    pub covered_from: Option<(Cell, V4)>,
    /// The voxel range the targets were chosen with (R).
    range: f64,
    /// Chunks the last selection looked at, and how many of them it left out
    /// because no surface can be there.
    pub considered: usize,
    pub skipped: usize,
    /// Batches that were shown before all their meshes were there.
    #[cfg(test)]
    pub(crate) torn: usize,
    /// When the last round was.
    round_at: Instant,
}

impl Drop for Terrain {
    fn drop(&mut self) {
        self.queue.state.lock().unwrap().shutdown = true;
        self.queue.cv.notify_all();
        for w in self.workers.drain(..) {
            let _ = w.join();
        }
    }
}

fn worker(queue: Arc<Queue>, done: Sender<(NodeKey, u64, MeshData)>) {
    loop {
        let (job, slow) = {
            let mut st = queue.state.lock().unwrap();
            loop {
                if st.shutdown {
                    return;
                }
                if st.limit == 0 || st.active < st.limit {
                    if let Some(j) = st.jobs.pop() {
                        st.active += 1;
                        break (j, st.slow);
                    }
                }
                st = queue.cv.wait(st).unwrap();
            }
        };
        let mut m = voxel::mesh_dug(&job.job, job.undug.as_deref());
        // here, not where the game's frames wait for it
        m.parts = Ball::around(&m.pos).into_iter().collect();
        std::thread::sleep(slow);
        queue.state.lock().unwrap().active -= 1;
        queue.cv.notify_one();
        if done.send((job.key, job.version, m)).is_err() {
            return;
        }
    }
}

impl Default for Terrain {
    fn default() -> Self {
        Self::new()
    }
}

impl Terrain {
    pub fn new() -> Terrain {
        // H3_MESH_WORKERS overrides the worker count (a small machine's worth
        // of meshing on a big one, for tests and probes); default: one less
        // than the CPU count, clamped.
        let n = std::env::var("H3_MESH_WORKERS")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or_else(|| {
                std::thread::available_parallelism()
                    .map(|n| n.get())
                    .unwrap_or(4)
                    .saturating_sub(1)
            })
            .clamp(1, 12);
        let queue = Arc::new(Queue {
            state: Mutex::new(QueueState::default()),
            cv: Condvar::new(),
        });
        let (tx, done) = channel();
        let workers = (0..n)
            .map(|i| {
                let (q, tx) = (queue.clone(), tx.clone());
                std::thread::Builder::new()
                    .name(format!("terrain-{i}"))
                    .spawn(move || worker(q, tx))
                    .expect("spawn terrain worker")
            })
            .collect();
        Terrain {
            queue,
            workers,
            done,
            built: HashMap::new(),
            incoming: HashMap::new(),
            incoming_ids: HashMap::new(),
            pending: HashMap::new(),
            shown: HashSet::new(),
            targets: vec![],
            target_d: vec![],
            versions: HashMap::new(),
            base: 0,
            key_versions: HashMap::new(),
            batches: VecDeque::new(),
            surface: HashMap::new(),
            undug: HashMap::new(),
            held: HashMap::new(),
            shown_dirty: true,
            select_dirty: true,
            selected_from: None,
            selected_at: Instant::now(),
            late: true,
            covered: 0.0,
            covered_from: None,
            range: 0.0,
            considered: 0,
            skipped: 0,
            #[cfg(test)]
            torn: 0,
            round_at: Instant::now(),
        }
    }

    pub fn worker_count(&self) -> usize {
        self.workers.len()
    }

    /// Let at most `limit` workers mesh at once (0: all of them).
    pub fn limit_workers(&self, limit: usize) {
        let mut st = self.queue.state.lock().unwrap();
        if st.limit != limit {
            st.limit = limit;
            self.queue.cv.notify_all();
        }
    }

    /// Make every chunk take `ms` milliseconds longer: a busy computer without one, for
    /// tests and probes.
    pub fn slow_meshing(&self, ms: u64) {
        self.queue.state.lock().unwrap().slow = Duration::from_millis(ms);
    }

    #[cfg(test)]
    pub(crate) fn busy_workers(&self) -> usize {
        self.queue.state.lock().unwrap().active
    }

    /// Forget everything (rules or seed changed); the meshes leave the screen.
    pub fn clear(&mut self, events: &mut Vec<MeshEvent>) {
        self.queue.state.lock().unwrap().jobs.clear();
        for b in self
            .built
            .values()
            .chain(self.incoming.values())
            .chain(self.held.values())
        {
            events.push(MeshEvent::Remove { id: b.id });
        }
        self.built.clear();
        self.incoming.clear();
        self.incoming_ids.clear();
        self.pending.clear();
        self.shown.clear();
        self.targets.clear();
        self.target_d.clear();
        self.versions.clear();
        self.key_versions.clear();
        // a worker may still be busy with a mesh of the world that is gone
        self.base = (self.base / WORLD + 1) * WORLD;
        self.held.clear();
        self.undug.clear();
        self.batches.clear();
        self.surface.clear();
        while self.done.try_recv().is_ok() {}
        self.covered = 0.0;
        self.covered_from = None;
        self.select_dirty = true;
        self.shown_dirty = true;
    }

    /// The fields of these cells changed: every chunk that reads them is rebuilt.
    /// (A cell owns its upper-face samples, so the cells below and beside it read it.)
    pub fn invalidate(&mut self, cells: &[Cell]) {
        let mut all: HashSet<Cell> = HashSet::new();
        for &c in cells {
            for (a, b) in [(0, 0), (-1, 0), (0, -1), (-1, -1)] {
                let n = c.offset(a, b);
                all.insert(n);
                for x in 0..2 {
                    for y in 0..2 {
                        all.insert(Cell::new(2 * n.i + x, 2 * n.j + y, n.k - 1));
                    }
                }
            }
        }
        for c in all {
            *self.versions.entry(c).or_default() += 1;
        }
    }

    /// The light within `radius` of `center` (chart of `cell`) changed: the chunks there
    /// are rebuilt when there is time, each on its own.
    pub fn relight(&mut self, cell: Cell, center: &V4, radius: f64) {
        for (k, b) in &mut self.built {
            let c = to_half(&hnorm(&chart_map(cell, k.cell).apply(center)));
            if k.dist(c) < radius {
                *self.key_versions.entry(*k).or_default() += 1;
                b.stale = true;
            }
        }
        self.select_dirty = true;
    }

    /// Every chunk is rebuilt, nearest first; the old ones stay on screen meanwhile.
    pub fn invalidate_all(&mut self) {
        self.base += 1;
        self.surface.clear();
        self.undug.clear();
        self.built.values_mut().for_each(|b| b.stale = true);
    }

    fn version(&self, key: &NodeKey) -> u64 {
        self.base
            + self.versions.get(&key.cell).unwrap_or(&0)
            + self.key_versions.get(key).unwrap_or(&0)
    }

    /// An edit changed values within `radius` of `center` (chart of `cell`): rebuild
    /// only the chunks that reach it, first, and show them all at once.
    pub fn invalidate_region(&mut self, cell: Cell, center: &V4, radius: f64) {
        let mut keys: HashSet<NodeKey> = HashSet::new();
        keys.extend(self.targets.iter().cloned());
        keys.extend(self.built.keys().cloned());
        keys.extend(self.incoming.keys().cloned());
        keys.extend(self.pending.keys().cloned());
        keys.extend(self.held.keys().cloned());
        let mut centers: HashMap<Cell, [f64; 3]> = HashMap::new();
        let wanted: HashSet<NodeKey> = self
            .targets
            .iter()
            .chain(self.shown.iter())
            .cloned()
            .collect();
        // A mesh made now has this edit in it, whichever batch it is made for. So the
        // edit may only wait for a batch after one whose meshes are all on their way.
        if self.batches.back().is_none_or(|b| b.started) {
            self.batches.push_back(Batch {
                need: HashMap::new(),
                regions: vec![],
                started: false,
                waited: 0.0,
            });
        }
        let mut bumped = vec![];
        for k in keys {
            let c = *centers.entry(k.cell).or_insert_with(|| {
                if k.cell == cell {
                    to_half(center)
                } else {
                    to_half(&hnorm(&chart_map(cell, k.cell).apply(center)))
                }
            });
            if k.dist(c) < radius {
                *self.key_versions.entry(k).or_default() += 1;
                if wanted.contains(&k) {
                    bumped.push(k);
                } else if let Some(b) = self.built.get_mut(&k) {
                    b.stale = true;
                }
            }
        }
        let need: Vec<(NodeKey, u64)> = bumped.into_iter().map(|k| (k, self.version(&k))).collect();
        let batch = self.batches.back_mut().unwrap();
        batch.regions.push((cell, *center, radius));
        batch.need.extend(need);
    }

    /// Whether `key` waits in a batch.
    fn batched(&self, key: &NodeKey) -> bool {
        self.batches.iter().any(|b| b.need.contains_key(key))
    }

    /// Whether `key` lies within any region of the newest batch.
    fn in_batch_region(&self, key: &NodeKey) -> bool {
        let Some(b) = self.batches.back() else {
            return false;
        };
        b.regions.iter().any(|(cell, center, radius)| {
            let c = if key.cell == *cell {
                *center
            } else {
                hnorm(&chart_map(*cell, key.cell).apply(center))
            };
            key.dist(to_half(&c)) < *radius
        })
    }

    /// Install the oldest batch once every chunk in it has its new mesh (or it waited
    /// long enough); then the next.
    fn try_finish_batch(&mut self, events: &mut Vec<MeshEvent>, tick: u64) {
        while let Some(b) = self.batches.front() {
            let ready = b.need.iter().all(|(k, v)| {
                [self.held.get(k), self.built.get(k)]
                    .iter()
                    .flatten()
                    .any(|x| x.version >= *v)
            });
            if !(ready || b.waited > BATCH_WAIT_S) {
                return;
            }
            #[cfg(test)]
            if !ready {
                self.torn += 1;
                for (k, v) in &b.need {
                    let version = |x: Option<&Built>| x.map(|x| x.version);
                    eprintln!(
                        "given up after {:.1} s on {k:?}: wants {v}, built {:?}, held {:?}, incoming \
                         {:?}, pending {:?}, a target: {}",
                        b.waited,
                        version(self.built.get(k)),
                        version(self.held.get(k)),
                        version(self.incoming.get(k)),
                        self.pending.get(k),
                        self.targets.contains(k),
                    );
                }
            }
            let b = self.batches.pop_front().unwrap();
            // the next one's meshes are only made from now on
            if let Some(next) = self.batches.front_mut() {
                next.waited = 0.0;
            }
            for k in b.need.keys() {
                if let Some(x) = self.held.remove(k) {
                    self.install(*k, x, events, tick);
                }
            }
        }
        // nothing batched any more: whatever is still held goes up
        if self.batches.is_empty() {
            for (k, x) in std::mem::take(&mut self.held) {
                self.install(k, x, events, tick);
            }
        }
    }

    /// The front end uploaded these meshes: they can replace what was there.
    pub fn uploaded(&mut self, ids: &[u64], events: &mut Vec<MeshEvent>, tick: u64) {
        for id in ids {
            let Some(key) = self.incoming_ids.remove(id) else {
                continue;
            };
            let Some(b) = self.incoming.remove(&key) else {
                continue;
            };
            self.hold_or_install(key, b, events, tick);
        }
        self.try_finish_batch(events, tick);
    }

    fn hold_or_install(&mut self, key: NodeKey, b: Built, events: &mut Vec<MeshEvent>, tick: u64) {
        if self.batched(&key) {
            // a slow computer takes long over a batch: that is no reason to give it up
            if let Some(first) = self.batches.front_mut() {
                if first.need.get(&key).is_some_and(|v| b.version >= *v) {
                    first.waited = 0.0;
                }
            }
            if let Some(old) = self.held.insert(key, b) {
                events.push(MeshEvent::Remove { id: old.id });
            }
        } else {
            self.install(key, b, events, tick);
        }
    }

    fn install(&mut self, key: NodeKey, mut b: Built, events: &mut Vec<MeshEvent>, tick: u64) {
        b.last_used = tick;
        b.stale = b.version < self.version(&key) && !self.batched(&key);
        if let Some(old) = self.built.insert(key, b) {
            events.push(MeshEvent::Remove { id: old.id });
        }
        self.shown_dirty = true;
    }

    /// Finest octree level: chunks whose cubes are about `voxel_m` meters.
    pub fn finest_level(r_meters: f64, voxel_m: f64, speed_m_s: f64) -> u8 {
        let cell_m = 0.85 * r_meters;
        let full = ((cell_m / (CHUNK_N as f64 * voxel_m)).log2().ceil().max(0.0) as i32).min(9);
        // when moving fast, detail you pass in a moment is not worth building
        let drop = (speed_m_s / 30.0).max(1.0).log2().floor() as i32;
        (full - drop).max(0) as u8
    }

    /// One round: take finished meshes, choose the wanted chunks, queue the nearest
    /// missing ones, and update what is shown. `forced` is ground beyond the voxel range.
    #[allow(clippy::too_many_arguments)]
    /// Returns whether what is on screen changed.
    pub fn update(
        &mut self,
        ctx: &mut Ctx,
        cell: Cell,
        p: &V4,
        range: f64,
        lmax: u8,
        forced: impl FnOnce() -> Vec<Forced>,
        r_meters: f64,
    ) -> bool {
        let took = self.round_at.elapsed().as_secs_f64().min(ROUND_S);
        self.round_at = Instant::now();
        if let Some(b) = self.batches.front_mut() {
            b.waited += took;
        }
        while let Ok((key, version, m)) = self.done.try_recv() {
            if version / WORLD < self.base / WORLD {
                // it shows a world that is gone (see `clear`)
                continue;
            }
            if self.pending.get(&key) == Some(&version) {
                self.pending.remove(&key);
            }
            let first_need = self.batches.iter().find_map(|b| b.need.get(&key).copied());
            if first_need.is_some_and(|v| version < v) {
                // older than any batch waits for: a newer mesh is on its way
                continue;
            }
            if let Some(old) = self.incoming.remove(&key) {
                self.incoming_ids.remove(&old.id);
                ctx.events.push(MeshEvent::Remove { id: old.id });
            }
            let id = *ctx.next_id;
            *ctx.next_id += 1;
            let b = Built {
                id,
                version,
                tris: m.tris(),
                stale: false,
                last_used: ctx.tick,
            };
            if m.is_empty() {
                self.hold_or_install(key, b, ctx.events, ctx.tick);
            } else {
                // edited chunks upload first, then nearer ones
                let edited = self.batched(&key);
                let order = if edited {
                    Order::Now(-1.0)
                } else {
                    Order::Near(key.cell)
                };
                ctx.events.push(MeshEvent::Add {
                    id,
                    kind: MeshKind::Voxel,
                    data: m,
                    order,
                });
                self.incoming_ids.insert(id, key);
                self.incoming.insert(key, b);
            }
        }
        // choose chunks at most ~8 times a second, and only after moving 5 m
        let moved = match self.selected_from {
            Some((c, q)) => Position::new(c, q).dist(&Position::new(cell, *p)) > 0.005,
            None => true,
        };
        self.late = self.select_dirty || moved;
        if self.select_dirty || (moved && self.selected_at.elapsed().as_secs_f64() > 0.12) {
            self.select_dirty = false;
            self.late = false;
            self.selected_from = Some((cell, *p));
            self.selected_at = Instant::now();
            self.range = range;
            self.select(ctx, cell, p, range, lmax, &forced());
            self.shown_dirty = true;
            // chunks an edit gave surface to (dug into solid wood) join its batch, and
            // those that were out of sight when it was made
            let new: Vec<(NodeKey, u64)> = if self.batches.is_empty() {
                vec![]
            } else {
                self.targets
                    .iter()
                    .filter(|k| !self.fit(k) && !self.batched(k) && self.in_batch_region(k))
                    .map(|k| (*k, self.version(k)))
                    .collect()
            };
            if let Some(b) = self.batches.back_mut() {
                b.need.extend(new);
            }
        }
        self.try_finish_batch(ctx.events, ctx.tick);
        self.schedule(ctx, cell, p, r_meters);
        if self.shown_dirty {
            self.shown_dirty = false;
            self.update_shown(ctx);
            return true;
        }
        false
    }

    /// Choose the chunks to show: split near the player (with hysteresis so chunks
    /// don't flip at a boundary), skip chunks with no surface.
    fn select(
        &mut self,
        ctx: &mut Ctx,
        cell: Cell,
        p: &V4,
        range: f64,
        lmax: u8,
        forced: &[Forced],
    ) {
        let ph0 = to_half(p);
        let near = crate::field::cells_near(cell, p, range).into_iter();
        let mut cells: HashMap<Cell, Vec<&Forced>> = near.map(|c| (c, vec![])).collect();
        for f in forced {
            if cell_dist(ph0, cell, f.cell) < f.range {
                cells.entry(f.cell).or_default().push(f);
            }
        }
        let was_split: HashSet<NodeKey> = self.shown.iter().filter_map(|k| k.parent()).collect();
        let mut out = vec![];
        let mut surface = HashMap::new();
        (self.considered, self.skipped) = (0, 0);
        for (c, forced) in cells {
            let f = ctx.index.cell_field(ctx.solids, c);
            if f.caps.is_empty() && f.edits.is_none() {
                continue;
            }
            let old = self.surface.remove(&c).filter(|s| Arc::ptr_eq(&s.0, &f));
            let mut known = old.map_or_else(HashMap::new, |s| s.1);
            let fields = HashMap::from([(c, f.clone())]);
            let ph = to_half(&chart_map(cell, c).apply(p));
            let mut stack = vec![NodeKey::root(c)];
            while let Some(n) = stack.pop() {
                self.considered += 1;
                let has = known.entry(n);
                if !*has
                    .or_insert_with(|| voxel::node_may_have_surface(&fields, &n, ctx.see_through))
                {
                    self.skipped += 1;
                    continue;
                }
                let d = n.dist(ph);
                let size = 2.0 * n.radius();
                let k = if was_split.contains(&n) {
                    SPLIT * 1.25
                } else {
                    SPLIT
                };
                if n.level < lmax && d < k * size {
                    stack.extend(n.children());
                } else if d < range || forced.iter().any(|f| f.wants(&n, d)) {
                    out.push((n, d));
                }
            }
            surface.insert(c, (f, known));
        }
        self.surface = surface;
        out.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
        self.target_d = out.iter().map(|x| x.1).collect();
        self.targets = out.into_iter().map(|x| x.0).collect();
        self.covered_from = self.selected_from;
    }

    /// Refill the job queue with the nearest chunks that need a (new) mesh.
    fn schedule(&mut self, ctx: &mut Ctx, cell: Cell, p: &V4, r_meters: f64) {
        let cap = self.workers.len() * QUEUE_PER_WORKER;
        let mut st = self.queue.state.lock().unwrap();
        // Take back what no worker has started, and re-sort everything. Not what the
        // batch that shows next waits for: made again, a chunk would hold scoops of the
        // next batch that its neighbour lacks, and the hole would end in a wall.
        let mut kept: Vec<Job> = vec![];
        for j in st.jobs.drain(..) {
            let need = self.batches.front().and_then(|b| b.need.get(&j.key));
            if need.is_some_and(|need| j.version >= *need) {
                kept.push(j);
            } else if self.pending.get(&j.key) == Some(&j.version) {
                self.pending.remove(&j.key);
            }
        }
        // A batch waits for every chunk in `need`, but movement can take those
        // chunks out of `targets`, and only `targets` ever get queued: without
        // this the batch stalls on its timeout with the old mesh still shown.
        // Drop the entries nobody will show again; the rest go first below.
        for b in self.batches.iter_mut() {
            b.need.retain(|k, v| {
                let met = [self.held.get(k), self.built.get(k)]
                    .iter()
                    .flatten()
                    .any(|x| x.version >= *v);
                met || self.targets.contains(k) || self.shown.contains(k)
            });
        }
        if let Some(b) = self.batches.front_mut() {
            b.started = true;
        }
        let mut jobs = Vec::with_capacity(cap);
        // an edit's chunks first, nearest first among them; then everything else
        let mut first: Vec<(NodeKey, f64)> = vec![];
        if let Some(b) = self.batches.front() {
            for (k, v) in &b.need {
                let met = [self.held.get(k), self.built.get(k)]
                    .iter()
                    .flatten()
                    .any(|x| x.version >= *v);
                if met {
                    continue;
                }
                let ph = to_half(&chart_map(cell, k.cell).apply(p));
                first.push((*k, k.dist(ph)));
            }
        }
        first.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
        let mut queued: HashSet<NodeKey> = HashSet::new();
        for key in first.iter().map(|(k, _)| k).chain(self.targets.iter()) {
            // all of the batch at once, so that its chunks show the same scoops
            if jobs.len() >= cap && queued.len() >= first.len() {
                break;
            }
            if !queued.insert(*key) {
                continue;
            }
            let v = self.version(key);
            // The batch that shows next is content with the version it asks for. While
            // you dig there is always a newer one; made at once, it would push out the
            // mesh that is on its way, again and again if uploads are slow.
            let first = self.batches.front().and_then(|b| b.need.get(key));
            let enough = first.map_or(v, |need| v.min(*need));
            let ready = [
                self.built.get(key),
                self.incoming.get(key),
                self.held.get(key),
            ]
            .iter()
            .flatten()
            .any(|b| b.version >= enough);
            if ready || self.pending.get(key).is_some_and(|p| *p >= enough) {
                continue;
            }
            let mut map = HashMap::new();
            for c in voxel::owner_cells(key.cell) {
                let f: Arc<CellField> = ctx.index.cell_field(ctx.solids, c);
                map.insert(c, f);
            }
            let undug = first.map(|_| kept_undug(&mut self.undug, key, ctx));
            let job = NodeJob {
                key: *key,
                fields: Arc::new(map),
                n: CHUNK_N,
                skirt: 2.0,
                color: crate::mesh::BARK,
                cave: voxel::cave(r_meters),
                see_through: ctx.see_through,
            };
            self.pending.insert(*key, v);
            jobs.push(Job {
                key: *key,
                version: v,
                job,
                undug,
            });
        }
        jobs.reverse(); // farthest first: workers pop the nearest
        jobs.append(&mut kept);
        let any = !jobs.is_empty();
        st.jobs = jobs;
        drop(st);
        if any {
            self.queue.cv.notify_all();
        }
    }

    /// Whether there is a mesh of `key` that goes with those around it.
    fn fit(&self, key: &NodeKey) -> bool {
        self.built.get(key).is_some_and(|b| !b.stale)
    }

    /// Show each wanted chunk that is on screen-ready; where one is not, keep what
    /// covered its place before (a coarser parent or finer children).
    fn update_shown(&mut self, ctx: &mut Ctx) {
        let prev = std::mem::take(&mut self.shown);
        let mut prev_by_cell: HashMap<Cell, Vec<NodeKey>> = HashMap::new();
        for k in &prev {
            prev_by_cell.entry(k.cell).or_default().push(*k);
        }
        let mut shown: HashSet<NodeKey> = HashSet::new();
        for t in &self.targets {
            if self.fit(t) || prev.contains(t) && self.built.contains_key(t) {
                shown.insert(*t);
                continue;
            }
            let mut a = t.parent();
            let mut found = false;
            while let Some(x) = a {
                if prev.contains(&x) && self.built.contains_key(&x) {
                    shown.insert(x);
                    found = true;
                    break;
                }
                a = x.parent();
            }
            if !found {
                if let Some(list) = prev_by_cell.get(&t.cell) {
                    for d in list
                        .iter()
                        .filter(|d| t.contains(d) && self.built.contains_key(d))
                    {
                        shown.insert(*d);
                        found = true;
                    }
                }
            }
            if !found && self.built.contains_key(t) {
                shown.insert(*t);
            }
        }
        let target_set: HashSet<NodeKey> = self.targets.iter().cloned().collect();
        for (k, b) in self.built.iter_mut() {
            if shown.contains(k) || target_set.contains(k) {
                b.last_used = ctx.tick;
            }
        }
        // keep a cache of built meshes; free the least recently used beyond it
        if self.built.len() > CHUNK_CACHE {
            let mut old: Vec<(u64, NodeKey)> = self
                .built
                .iter()
                .filter(|(k, _)| !shown.contains(k) && !target_set.contains(k))
                .map(|(k, b)| (b.last_used, *k))
                .collect();
            old.sort();
            for (_, k) in old.into_iter().take(self.built.len() - CHUNK_CACHE) {
                if let Some(b) = self.built.remove(&k) {
                    ctx.events.push(MeshEvent::Remove { id: b.id });
                }
            }
        }
        self.shown = shown;
        let first_missing = self
            .targets
            .iter()
            .position(|t| !self.built.contains_key(t));
        self.covered = match first_missing {
            // (a patch around a far hole says nothing about what is before it)
            Some(i) => self.target_d[i].min(self.range),
            // everything wanted is there: the terrain is complete out to the range
            None => self.range,
        };
    }

    /// Draw list entries for the chunks on screen, and their triangle count.
    pub fn draws(&self) -> (Vec<(u64, Cell)>, usize) {
        let mut out = Vec::with_capacity(self.shown.len());
        let mut tris = 0;
        for k in &self.shown {
            if let Some(b) = self.built.get(k) {
                if b.tris > 0 {
                    out.push((b.id, k.cell));
                    tris += b.tris;
                }
            }
        }
        (out, tris)
    }

    /// Chunks on screen that were meshed for nothing: they hold no triangle.
    pub fn empty(&self) -> usize {
        let blank = |k: &&NodeKey| self.built.get(k).is_some_and(|b| b.tris == 0);
        self.shown.iter().filter(blank).count()
    }

    /// Whether every chunk wanted here is built at its current version.
    pub fn settled(&self) -> bool {
        let fit = |k: &NodeKey| {
            let b = self.built.get(k);
            b.is_some_and(|b| b.version == self.version(k))
        };
        !self.late && self.targets.iter().all(fit)
    }

    /// Cells with ground that is wanted and not on screen, if that is known: chunks may
    /// have to be chosen first.
    pub fn missing(&self) -> Option<HashSet<Cell>> {
        let known = !self.late && !self.select_dirty && !self.shown_dirty;
        let missing = self.targets.iter().filter(|t| !self.shown.contains(t));
        known.then(|| missing.map(|t| t.cell).collect())
    }

    /// The meshes that show the ground of a cell, or None if some of it is missing.
    #[cfg(test)]
    pub(crate) fn shows(&self, cell: Cell) -> Option<Vec<u64>> {
        let mut out = vec![];
        for t in self.targets.iter().filter(|t| t.cell == cell) {
            let same = |k: &&NodeKey| k.contains(t) || t.contains(k);
            let there: Vec<_> = self.shown.iter().filter(same).collect();
            if there.is_empty() {
                return None;
            }
            let meshes = there.iter().filter_map(|k| self.built.get(k));
            out.extend(meshes.filter(|b| b.tris > 0).map(|b| b.id));
        }
        Some(out)
    }

    /// Look at every chunk again.
    #[cfg(test)]
    pub(crate) fn forget_surfaces(&mut self) {
        self.surface.clear();
        self.select_dirty = true;
    }

    /// Where the player was when the chunks were chosen.
    #[cfg(test)]
    pub fn selected_from(&self) -> Option<Position> {
        self.selected_from.map(|(c, p)| Position::new(c, p))
    }

    /// Chunks wanted and not on screen yet (queued, meshing or uploading).
    pub fn in_flight(&self) -> usize {
        self.pending.len() + self.incoming.len() + self.held.len()
    }

    /// The version `key` should have now, and the one on screen.
    #[cfg(test)]
    pub(crate) fn versions(&self, key: &NodeKey) -> (u64, Option<u64>) {
        let shown = self.shown.contains(key).then(|| self.built[key].version);
        (self.version(key), shown)
    }

    /// How many edits the mesh on screen for `key` is behind.
    #[cfg(test)]
    pub(crate) fn behind(&self, key: &NodeKey) -> u64 {
        let never = self.base / WORLD * WORLD;
        self.version(key) - self.built.get(key).map_or(never, |b| b.version)
    }

    /// Whether the mesh on screen for `key` claims to be newer than the ground is.
    #[cfg(test)]
    pub(crate) fn ahead(&self, key: &NodeKey) -> bool {
        self.built
            .get(key)
            .is_some_and(|b| b.version > self.version(key))
    }

    /// Whether an edit's chunks are still being rebuilt.
    pub fn editing(&self) -> bool {
        !self.batches.is_empty()
    }

    /// As if nothing had been done for so many seconds.
    #[cfg(test)]
    pub(crate) fn stand_still(&mut self, seconds: f64) {
        self.round_at -= std::time::Duration::from_secs_f64(seconds);
    }

    /// How many edit batches wait, the oldest one's age (s), and its chunk
    /// count. For probes and tests.
    pub(crate) fn batch_wait(&self) -> (usize, f64, usize) {
        match self.batches.front() {
            Some(b) => (self.batches.len(), b.waited, b.need.len()),
            None => (0, 0.0, 0),
        }
    }
}
