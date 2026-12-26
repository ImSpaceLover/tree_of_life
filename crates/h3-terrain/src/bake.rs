//! Edits baked into voxel values, as games with diggable terrain do.
//!
//! The edit list stays the record of what the player did (saves, and the ops physics
//! has not seen yet). But reading the field never walks it: each edit, when made,
//! updates the field values stored at the finest terrain grid points near it, per
//! cell, in sparse 8³ bricks. An edit then costs in proportion to its size, and
//! reading a value is one lookup, however much the player dug in one place before.
//!
//! * The grid is that of the finest chunks: `n = 2^level · CHUNK_N` points per cell
//!   axis in (u, v, τ). Each cell stores its own closed box (indices `0..=n`), so a
//!   face point is stored on both sides, each in its own chart.
//! * An edit only updates points within `band` of its solid. Leaving out an edit
//!   farther away changes a value only where |f| > band, and never its sign, so
//!   the surface, normals and collision see exact values.
//! * What was dug out is counted in whole cm³ ([`Tally`]): a point stands for the
//!   volume around it, and how full that is follows from the distance stored there.
//!   Only a point that is emptier than it ever was gives anything, so filling and
//!   digging the same place again gives nothing.
//! * Copy-on-write: bricks are shared (`Arc`) between versions, so snapshots and
//!   meshing jobs keep a consistent copy while new edits go in.

use crate::edits::{apply_edit, solid_sdf, EditOp};
use crate::field::CellField;
use crate::lorentz::*;
use crate::materials::Tally;
use crate::tiling::*;
use crate::voxel::CHUNK_N;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// How far (m) from an edit's solid the grid values are updated. Values farther
/// out may ignore the edit where |f| exceeds this, so sphere traces in edited
/// cells step at most `BAKE_BAND_M - 2 m` (two grid diagonals of slack).
pub const BAKE_BAND_M: f64 = 4.0;
/// Largest trusted step (m) inside an edited cell: see `BAKE_BAND_M`.
pub const BAKE_SAFE_STEP_M: f64 = 2.0;

const B: usize = 8;
const B3: usize = B * B * B;

type Brick = Arc<[f32; B3]>;

/// One cell's edited field values. NaN in a brick means "not edited here".
#[derive(Clone, Debug)]
pub struct CellEdits {
    pub level: u8,
    /// Grid intervals per cell axis (points run 0..=n).
    pub n: u32,
    bricks: HashMap<[u32; 3], Brick>,
    /// How full each point was at its emptiest, where something was filled in; NaN
    /// where nothing was, and it is as full as it ever was at its emptiest.
    least: HashMap<[u32; 3], Brick>,
    /// Chunks (level, x, y, z) at any level whose samples touch a brick.
    nodes: HashSet<(u8, u32, u32, u32)>,
}

impl CellEdits {
    pub fn new(level: u8) -> CellEdits {
        CellEdits {
            level,
            n: (1u32 << level) * CHUNK_N as u32,
            bricks: HashMap::new(),
            least: HashMap::new(),
            nodes: HashSet::new(),
        }
    }
    /// The stored value at grid point (i, j, k), if an edit set it.
    #[inline]
    pub fn get(&self, i: u32, j: u32, k: u32) -> Option<f64> {
        read(&self.bricks, i, j, k)
    }
    /// The volume (R³) that a grid point of layer `k` stands for.
    fn volume(&self, k: u32) -> f64 {
        let n = self.n as f64;
        let z = 2f64.powf(k as f64 / n);
        std::f64::consts::LN_2 / (n * n * n * z * z)
    }
    /// Whether most of what is at `p` was filled in. `base` gives unedited values.
    pub fn packed(&self, p: &V4, base: impl Fn(&V4) -> f64) -> bool {
        if self.least.is_empty() {
            return false;
        }
        let Some((i, w)) = self.around(p) else {
            return false;
        };
        let corners = corners(i, w);
        if !corners
            .iter()
            .any(|&([i, j, k], _)| read(&self.least, i, j, k).is_some())
        {
            return false;
        }
        let (mut now, mut grown) = (0.0, 0.0);
        for ([i, j, k], wt) in corners {
            let f = self
                .get(i, j, k)
                .unwrap_or_else(|| base(&self.point(i, j, k)));
            let full = fullness(f, self.volume(k).cbrt());
            now += wt * full;
            grown += wt * read(&self.least, i, j, k).unwrap_or(full);
        }
        grown < 0.5 * now
    }
    /// Whether the chunk (level, x, y, z) of this cell reads any edited value.
    pub fn touches_node(&self, level: u8, x: u32, y: u32, z: u32) -> bool {
        self.nodes.contains(&(level, x, y, z))
    }
    pub fn bricks(&self) -> usize {
        self.bricks.len()
    }
    /// Grid point (i, j, k) as a point of the cell's chart.
    #[inline]
    pub fn point(&self, i: u32, j: u32, k: u32) -> V4 {
        let n = self.n as f64;
        to_h(i as f64 / n, j as f64 / n, 2f64.powf(k as f64 / n))
    }
    /// The field at `p` (in the cell's chart) blended from the 8 grid points around
    /// it, or None where none of them was edited. `base` gives unedited values.
    pub fn blend(&self, p: &V4, base: impl Fn(&V4) -> f64) -> Option<f64> {
        let (i, w) = self.around(p)?;
        let corners = corners(i, w);
        let vals = corners.map(|([i, j, k], _)| self.get(i, j, k));
        if vals.iter().all(|v| v.is_none()) {
            return None;
        }
        let mut f = 0.0;
        for (([i, j, k], wt), v) in corners.into_iter().zip(vals) {
            if wt == 0.0 {
                continue;
            }
            f += wt * v.unwrap_or_else(|| base(&self.point(i, j, k)));
        }
        Some(f)
    }

    /// The grid point below `p` on every axis, and how far `p` is from there to the
    /// next. None outside the cell.
    fn around(&self, p: &V4) -> Option<([u32; 3], [f64; 3])> {
        let ph = to_half(p);
        let n = self.n as f64;
        let g = [ph[0] * n, ph[1] * n, ph[2].log2() * n];
        if !g.iter().all(|x| *x >= 0.0 && *x <= n) {
            return None;
        }
        let i = g.map(|x| (x.floor() as u32).min(self.n - 1));
        let w = [g[0] - i[0] as f64, g[1] - i[1] as f64, g[2] - i[2] as f64];
        Some((i, w))
    }

    /// Apply `op` to the stored values of `cell` within `band` (R) of its solid.
    /// `base` is the cell's generated field (unedited values come from it).
    /// What was dug out is added to `dug`. Returns how many grid points it updated.
    pub fn bake_op(
        &mut self,
        base: &CellField,
        cell: Cell,
        op: &EditOp,
        band: f64,
        mut dug: Option<&mut Tally>,
    ) -> usize {
        let (center, shape) = if op.cell == cell {
            (op.center, op.shape)
        } else {
            let m = chart_map(op.cell, cell);
            (hnorm(&m.apply(&op.center)), op.shape.transformed(&m))
        };
        // a geodesic ball is a Euclidean ball in the half-space model
        let reach = op.radius + band;
        let c = to_half(&center);
        let (zc, re) = (c[2] * reach.cosh(), c[2] * reach.sinh());
        let n = self.n as f64;
        let lo = |x: f64| (x * n).ceil().max(0.0) as i64;
        let hi = |x: f64| (x * n).floor().min(n) as i64;
        let (i0, i1) = (lo(c[0] - re), hi(c[0] + re));
        let (j0, j1) = (lo(c[1] - re), hi(c[1] + re));
        let (k0, k1) = (lo((zc - re).log2()), hi((zc + re).log2()));
        if i0 > i1 || j0 > j1 || k0 > k1 {
            return 0;
        }
        let mut count = 0;
        let us: Vec<f64> = (i0..=i1).map(|i| i as f64 / n).collect();
        let vs: Vec<f64> = (j0..=j1).map(|j| j as f64 / n).collect();
        for k in k0..=k1 {
            let z = 2f64.powf(k as f64 / n);
            let volume = self.volume(k as u32);
            let width = volume.cbrt();
            let cm3 = volume * (100.0 * base.makeup.r_meters).powi(3);
            for (jj, &v) in vs.iter().enumerate() {
                for (ii, &u) in us.iter().enumerate() {
                    // cheap Euclidean test before the exact distance
                    let (dx, dy, dz) = (u - c[0], v - c[1], z - zc);
                    if dx * dx + dy * dy + dz * dz > re * re {
                        continue;
                    }
                    let p = to_h(u, v, z);
                    let d = solid_sdf(&center, op.radius, &shape, &p);
                    if d > band {
                        continue;
                    }
                    let (i, j) = ((i0 + ii as i64) as u32, (j0 + jj as i64) as u32);
                    let k = k as u32;
                    // rounded as it would be kept, or an edit that changes nothing here
                    // would still seem to dig out a crumb
                    let prev = self
                        .get(i, j, k)
                        .unwrap_or_else(|| base.eval_base(&p) as f32 as f64);
                    let x = apply_edit(prev, d, op.mode) as f32;
                    self.set(i, j, k, x);
                    count += 1;
                    let (was, is) = (fullness(prev, width), fullness(x as f64, width));
                    if is == was {
                        continue;
                    }
                    let least = read(&self.least, i, j, k);
                    let left = least.unwrap_or(was).min(is);
                    if least.is_some() || is > was {
                        write(&mut self.least, i, j, k, left as f32);
                    }
                    if let Some(dug) = dug.as_mut().filter(|_| left < least.unwrap_or(was)) {
                        // points on the cell's walls are in the next cell too
                        let wall = |x: u32| (x == 0 || x == self.n) as i32;
                        let cm3 = cm3 * 0.5f64.powi(wall(i) + wall(j) + wall(k));
                        let whole = |full: f64| (cm3 * full as f32 as f64).round() as u64;
                        let got = whole(least.unwrap_or(was)) - whole(left);
                        dug[base.grown(&p)] += got;
                    }
                }
            }
        }
        count
    }

    fn set(&mut self, i: u32, j: u32, k: u32, x: f32) {
        if write(&mut self.bricks, i, j, k, x) {
            self.add_nodes(brick(i, j, k));
        }
    }

    /// Register the chunks at every level whose samples (their closed boxes) touch
    /// brick `key`.
    fn add_nodes(&mut self, key: [u32; 3]) {
        for l in 0..=self.level {
            let s = (1u32 << (self.level - l)) * CHUNK_N as u32;
            let count = 1u32 << l;
            let axis = |b: u32| -> Vec<u32> {
                let first = b * B as u32;
                let mut v = vec![];
                if first / s < count {
                    v.push(first / s);
                }
                if first.is_multiple_of(s) && first / s > 0 {
                    v.push(first / s - 1);
                }
                v
            };
            for x in axis(key[0]) {
                for y in axis(key[1]) {
                    for z in axis(key[2]) {
                        self.nodes.insert((l, x, y, z));
                    }
                }
            }
        }
    }
}

#[inline]
fn brick(i: u32, j: u32, k: u32) -> [u32; 3] {
    [i / B as u32, j / B as u32, k / B as u32]
}

/// The value stored at a grid point, if there is one.
#[inline]
fn read(bricks: &HashMap<[u32; 3], Brick>, i: u32, j: u32, k: u32) -> Option<f64> {
    let b = bricks.get(&brick(i, j, k))?;
    let v = b[slot(i, j, k)];
    (!v.is_nan()).then_some(v as f64)
}

/// Store a value at a grid point. Returns whether that took a new brick.
fn write(bricks: &mut HashMap<[u32; 3], Brick>, i: u32, j: u32, k: u32, x: f32) -> bool {
    let mut new = false;
    let b = bricks.entry(brick(i, j, k)).or_insert_with(|| {
        new = true;
        Arc::new([f32::NAN; B3])
    });
    Arc::make_mut(b)[slot(i, j, k)] = x;
    new
}

/// The eight grid points around a place, and how much each counts there.
fn corners(i: [u32; 3], w: [f64; 3]) -> [([u32; 3], f64); 8] {
    std::array::from_fn(|c| {
        let up = [c & 1, (c >> 1) & 1, (c >> 2) & 1];
        let at = [0, 1, 2].map(|a| i[a] + up[a] as u32);
        let share = |a: usize| if up[a] == 1 { w[a] } else { 1.0 - w[a] };
        (at, share(0) * share(1) * share(2))
    })
}

/// How much of the space around a grid point is ground (0 to 1), when the surface is
/// `f` away and the space is `width` across.
#[inline]
fn fullness(f: f64, width: f64) -> f64 {
    (0.5 - f / width).clamp(0.0, 1.0)
}

#[inline]
fn slot(i: u32, j: u32, k: u32) -> usize {
    (i as usize % B) + B * ((j as usize % B) + B * (k as usize % B))
}

/// The edit list and every cell's baked values. Cells whose generated wood changed
/// (solids streamed in or out) or whose grid changed are rebaked when next read.
#[derive(Default)]
pub struct Baker {
    pub level: u8,
    /// Band (R): see `BAKE_BAND_M`.
    pub band: f64,
    ops: Vec<EditOp>,
    by_cell: HashMap<Cell, Vec<u32>>,
    cells: HashMap<Cell, Arc<CellEdits>>,
    stale: HashSet<Cell>,
    /// Grid points updated so far (a measure of baking work).
    pub points: usize,
}

impl Baker {
    pub fn new(level: u8, band: f64) -> Baker {
        Baker {
            level,
            band,
            ..Default::default()
        }
    }
    /// Change the grid or band: everything is rebaked as it is read.
    pub fn set_grid(&mut self, level: u8, band: f64) {
        if level == self.level && band == self.band {
            return;
        }
        self.level = level;
        self.band = band;
        self.cells.clear();
        self.stale = self.by_cell.keys().cloned().collect();
    }
    pub fn clear(&mut self) {
        self.ops.clear();
        self.by_cell.clear();
        self.cells.clear();
        self.stale.clear();
    }
    pub fn len(&self) -> usize {
        self.ops.len()
    }
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }
    /// Record `op` and return the cells whose values it reaches. With `now`, those
    /// cells are baked at once (it gives a cell's generated field, and takes what was
    /// dug out); without, they are baked when next read.
    pub fn push(
        &mut self,
        op: EditOp,
        mut now: Option<(&mut dyn FnMut(Cell) -> CellField, &mut Tally)>,
    ) -> Vec<Cell> {
        let id = self.ops.len() as u32;
        self.ops.push(op);
        let cells = crate::field::cells_near(op.cell, &op.center, op.radius + self.band + 0.002);
        for &c in &cells {
            if let Some((base, dug)) = now.as_mut() {
                let f = base(c);
                // first bring it up to date: only the new edit gives anything
                self.get(c, &f);
                let e = self
                    .cells
                    .entry(c)
                    .or_insert_with(|| Arc::new(CellEdits::new(self.level)));
                self.points += Arc::make_mut(e).bake_op(&f, c, &op, self.band, Some(dug));
            } else {
                self.stale.insert(c);
            }
            self.by_cell.entry(c).or_default().push(id);
        }
        cells
    }
    /// Mark cells whose generated field changed. Returns those that hold edits.
    pub fn changed(&mut self, cells: &[Cell]) -> Vec<Cell> {
        let mut out = vec![];
        for c in cells {
            if self.by_cell.contains_key(c) {
                self.stale.insert(*c);
                out.push(*c);
            }
        }
        out
    }
    pub fn is_stale(&self, c: Cell) -> bool {
        self.stale.contains(&c)
    }
    /// The cell's baked values, rebaking it first if needed (`base` is its
    /// generated field).
    pub fn get(&mut self, c: Cell, base: &CellField) -> Option<Arc<CellEdits>> {
        if self.stale.remove(&c) {
            let mut e = CellEdits::new(self.level);
            for &id in self.by_cell.get(&c).map(|v| v.as_slice()).unwrap_or(&[]) {
                self.points += e.bake_op(base, c, &self.ops[id as usize], self.band, None);
            }
            self.cells.insert(c, Arc::new(e));
        }
        self.cells.get(&c).cloned()
    }
}

/// The baking grid level and band (R) for these settings: the finest chunks' grid
/// (as physics uses), at most ~1 m spacing.
pub fn bake_grid(params: &crate::params::WorldParams) -> (u8, f64) {
    let level =
        crate::terrain::Terrain::finest_level(params.r_meters, params.voxel_m.min(1.0), 0.0);
    (level, BAKE_BAND_M / params.r_meters)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edits::EditMode;
    use crate::field::FieldIndex;
    use crate::params::WorldParams;
    use crate::rng::Rng;
    use crate::solid::{spawn_slot, Capsule, Solid};
    use crate::tree::generate;

    fn setup() -> (WorldParams, HashMap<Cell, Arc<Solid>>, FieldIndex, Capsule) {
        let params = WorldParams::default();
        let t = Arc::new(generate(&params, spawn_slot()));
        let mut solids = HashMap::new();
        solids.insert(t.slot, t.clone());
        let mut index = FieldIndex::new();
        index.add_solid(&t);
        let cap = *t
            .caps
            .iter()
            .max_by(|a, b| a.r0.partial_cmp(&b.r0).unwrap())
            .unwrap();
        (params, solids, index, cap)
    }

    #[test]
    fn baked_field_matches_the_edits_applied_in_order() {
        let (params, solids, mut index, cap) = setup();
        let r_m = params.r_meters;
        let slot = spawn_slot();
        let mid = hnorm(&add(&cap.a, &cap.b));
        let surf = exp_map(&mid, &cap.n0, cap.r0);
        let basis = crate::islands::tangent_basis(&surf);
        let mut rng = Rng::new(11);
        let mut ops = vec![];
        for n in 0..300 {
            let mut d = [0.0; 4];
            for e in &basis {
                d = lin(&d, 1.0, e, (rng.next() - 0.5) * 12.0 / r_m);
            }
            let len = mdot(&d, &d).sqrt();
            let p = if len > 0.0 {
                exp_map(&surf, &scale(&d, 1.0 / len), len)
            } else {
                surf
            };
            let (c, m) = locate(slot, &p);
            let mode = if n % 4 == 3 {
                EditMode::Fill
            } else {
                EditMode::Dig
            };
            let op = EditOp::ball(c, m.apply(&p), (0.5 + 1.5 * rng.next()) / r_m, mode);
            index.push_edit(&solids, op);
            ops.push(op);
        }
        let band = BAKE_BAND_M / r_m;
        let (cell, m) = locate(slot, &surf);
        let q = m.apply(&surf);
        let f = index.cell_field(&solids, cell);
        let e = f.edits.clone().expect("the cell holds edits");
        let base = CellField {
            cell,
            caps: f.caps.clone(),
            features: f.features.clone(),
            ..Default::default()
        };
        let ph = to_half(&q);
        let n = e.n as f64;
        let g = [ph[0] * n, ph[1] * n, ph[2].log2() * n].map(|x| x.round() as i64);
        let (mut near, mut checked) = (0, 0);
        for k in -12..=12i64 {
            for j in -12..=12i64 {
                for i in -12..=12i64 {
                    let idx = [g[0] + i, g[1] + j, g[2] + k];
                    if idx.iter().any(|x| *x < 0 || *x > e.n as i64) {
                        continue;
                    }
                    let (a, b, c) = (idx[0] as u32, idx[1] as u32, idx[2] as u32);
                    let p = e.point(a, b, c);
                    let mut exact = base.eval_base(&p);
                    for op in &ops {
                        exact = apply_edit(exact, op.sdf_in(cell, &p), op.mode);
                    }
                    let got = e.get(a, b, c).unwrap_or_else(|| base.eval_base(&p));
                    checked += 1;
                    assert_eq!(
                        got < 0.0,
                        exact < 0.0,
                        "sign differs at {idx:?}: {got} vs {exact}"
                    );
                    if exact.abs() < band {
                        near += 1;
                        assert!(
                            (got - exact).abs() < 1e-6 * exact.abs().max(1e-3),
                            "{got} vs {exact} at {idx:?}"
                        );
                    }
                }
            }
        }
        assert!(
            near > 1000,
            "few points near the surface: {near} of {checked}"
        );
    }

    #[test]
    fn an_edit_updates_the_same_number_of_points_however_much_was_dug_there() {
        use crate::voxel::{mesh_node, owner_cells, NodeJob, NodeKey};
        use std::time::{Duration, Instant};
        let (params, solids, mut index, cap) = setup();
        let r_m = params.r_meters;
        let slot = spawn_slot();
        let mid = hnorm(&add(&cap.a, &cap.b));
        let surf = exp_map(&mid, &cap.n0, cap.r0);
        let (cell, m) = locate(slot, &surf);
        let q = m.apply(&surf);
        let l = index.bake_level();
        let ph = to_half(&q);
        let s = (1u64 << l) as f64;
        let key = NodeKey {
            cell,
            level: l,
            x: (ph[0] * s) as u32,
            y: (ph[1] * s) as u32,
            z: (ph[2].log2() * s) as u32,
        };
        let mut rng = Rng::new(5);
        // scoops wandering within 2 m of one spot, like holding the dig button
        // work is counted in grid points updated, not timed: tests run in
        // parallel, so wall-clock times depend on what else is running
        let mut scoop = |index: &mut FieldIndex| -> usize {
            let d = [rng.next() - 0.5, rng.next() - 0.5, rng.next() - 0.5, 0.0];
            let p = exp_map(&q, &snorm(&tangent_at(&q, &d)), 2.0 * rng.next() / r_m);
            let before = index.baked_points();
            index.push_edit(&solids, EditOp::ball(cell, p, 1.0 / r_m, EditMode::Dig));
            index.baked_points() - before
        };
        let mesh = |index: &mut FieldIndex| -> (Duration, usize) {
            let fields = Arc::new(
                owner_cells(cell)
                    .into_iter()
                    .map(|c| (c, index.cell_field(&solids, c)))
                    .collect(),
            );
            let job = NodeJob {
                key,
                fields,
                n: CHUNK_N,
                skirt: 2.0,
                color: [1.0; 3],
                cave: (2.0 / r_m, 14.0 / r_m),
                see_through: false,
            };
            let t0 = Instant::now();
            let m = mesh_node(&job);
            (t0.elapsed(), m.tris())
        };
        let early: usize = (0..20).map(|_| scoop(&mut index)).sum();
        let (mesh_early, _) = mesh(&mut index);
        for _ in 0..2000 {
            scoop(&mut index);
        }
        let late: usize = (0..20).map(|_| scoop(&mut index)).sum();
        let (mesh_late, tris) = mesh(&mut index);
        // meshing reads one stored value per sample and never the edit list, so
        // its cost can't grow with it; the times are only for information
        eprintln!("20 edits: {early} points early, {late} after 2000; chunk mesh: {mesh_early:?}, then {mesh_late:?}");
        assert!(early > 1000, "few points baked: {early}");
        assert!(
            late * 2 < early * 3,
            "edits did more work: {early} -> {late} points"
        );
        assert!(tris > 0, "the dug chunk meshes");
    }
}
