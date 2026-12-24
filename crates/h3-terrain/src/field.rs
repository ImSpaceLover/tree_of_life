//! The terrain's signed distance field: a smooth union of the solids' tapered
//! capsules, with bark relief, and the player's edits baked into grid values on top
//! (see `bake`).
//!
//! Each cell gets a cached `CellField` holding every capsule that can affect it,
//! already transformed into the cell's chart, and its baked edits, so evaluation is
//! cheap and can run on worker threads.

use crate::bake::{Baker, CellEdits};
use crate::edits::EditOp;
use crate::lorentz::*;
use crate::params::SLOT;
use crate::solid::{Capsule, CapsuleKind, Solid};
use crate::tiling::*;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

/// Largest smooth-union radius (R).
pub const BLEND: f64 = 0.04;
/// How deep the bark relief goes at most, as a fraction of the radius (see `bark`).
pub const BARK_AMP_MAX: f64 = 0.015;
/// The tube shader's bark pattern darkens by 0.8..1.0; voxel bark takes its average.
pub const TUBE_BARK_SHADE: f32 = 0.9;
/// Value returned far from everything.
pub const FAR: f64 = 4.0;

#[inline]
fn smin(a: f64, b: f64, k: f64) -> f64 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

/// How far from each other two chains of radius `r` start to melt together.
#[inline]
fn blend_width(r: f64) -> f64 {
    (0.35 * r).clamp(0.002, BLEND)
}

#[derive(Clone, Debug, Default)]
pub struct CellField {
    pub cell: Cell,
    pub caps: Vec<Capsule>,
    /// The player's edits, baked (None where there are none).
    pub edits: Option<Arc<CellEdits>>,
}

impl CellField {
    /// Signed distance at `p`, given in this cell's chart: exact where nothing was
    /// edited, blended from the baked grid values near edits.
    pub fn eval(&self, p: &V4) -> f64 {
        if let Some(e) = &self.edits {
            if let Some(f) = e.blend(p, |q| self.eval_base(q)) {
                return f;
            }
        }
        self.eval_base(p)
    }
    /// A field with `ops` baked on a grid of `level` (for tests and tools).
    pub fn baked(
        cell: Cell,
        caps: Vec<Capsule>,
        ops: &[EditOp],
        level: u8,
        band: f64,
    ) -> CellField {
        let mut f = CellField {
            cell,
            caps,
            edits: None,
        };
        let mut e = CellEdits::new(level);
        for op in ops {
            e.bake_op(&f, cell, op, band);
        }
        f.edits = (e.bricks() > 0).then(|| Arc::new(e));
        f
    }
    /// The value at grid point (i, j, k) of the baked grid, if an edit set it.
    #[inline]
    pub fn edited_at(&self, i: u32, j: u32, k: u32) -> Option<f64> {
        self.edits.as_ref()?.get(i, j, k)
    }
    /// The generated terrain at `p`, before any edits.
    pub fn eval_base(&self, p: &V4) -> f64 {
        let mut f = FAR;
        for c in &self.caps {
            let (d, t, _) = c.closest(p);
            let r = c.radius_at(t);
            let mut g = d - r;
            if g > f + BLEND {
                continue;
            }
            if g < 0.05 + 0.1 * r && c.kind == CapsuleKind::Tube {
                g -= r * bark(c, p, t);
            }
            f = smin(f, g, blend_width(r));
        }
        f
    }
    /// Bark color at `p`: that of the nearest chain's tube mesh (its radius and the
    /// solid's tint, darkened like the tube's average bark pattern), so voxel terrain
    /// and tubes match. None when there are no chaines.
    pub fn bark_color(&self, p: &V4) -> Option<[f32; 3]> {
        let mut best: Option<(f64, &crate::solid::Capsule)> = None;
        for c in &self.caps {
            let d = c.sdf(p);
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, c));
            }
        }
        let (_, c) = best?;
        if c.kind != CapsuleKind::Tube {
            return Some(self.patch_color(p, c.tint));
        }
        let (_, t, _) = c.closest(p);
        Some(crate::mesh::bark_color(c.radius_at(t), c.tint).map(|x| x * TUBE_BARK_SHADE))
    }
    /// Large smooth shapes are checkered, about a tenth of R to a patch, or nothing on
    /// them would show how far you go.
    fn patch_color(&self, p: &V4, tint: f64) -> [f32; 3] {
        let [u, v, w] = to_half(p);
        let odd = [u, v, w.log2()]
            .iter()
            .fold(0, |n, x| n + (x * 8.0).floor() as i64)
            .rem_euclid(2);
        let k = if odd == 1 { 1.25 } else { 0.8 };
        crate::mesh::bark_color(1.0, tint * k)
    }
    /// The least and the most `eval_base` can be within `radius` of `p`.
    ///
    /// Moving by `radius` changes a capsule's distance by at most `radius` (times
    /// the slope of its taper), bark by its amplitude; blending only ever lowers
    /// the field, more when its parts are lower or its width is larger, so blending
    /// the lowest values with the largest widths gives the least.
    pub fn bounds(&self, p: &V4, radius: f64) -> (f64, f64) {
        let (mut lo, mut hi) = (FAR, FAR);
        for c in &self.caps {
            let r = c.r0.max(c.r1);
            let taper = (c.r1 - c.r0) / c.len.max(1e-9);
            let slack = radius * (1.0 + taper * taper).sqrt() + r * BARK_AMP_MAX;
            let d = c.sdf(p);
            lo = smin(lo, d - slack, blend_width(r));
            hi = hi.min(d + slack);
        }
        (lo, hi)
    }
}

/// Bark relief as a fraction of the radius: plates and cracks in the chain's own
/// coordinates (arc length along it, angle around it), so it follows every chain.
#[inline]
fn bark(c: &Capsule, p: &V4, t: f64) -> f64 {
    let a = (c.s0 + t) / c.rref * 1.5;
    let th = mdot(p, &c.m0).atan2(mdot(p, &c.n0));
    let plates = (a * 2.1 + 2.4 * (th * 7.0 + a * 0.6).sin()).sin()
        * (th * 13.0 + 1.7 * (a * 1.3).sin()).sin();
    let fine = (a * 11.0 + th * 3.0).sin() * (th * 41.0 + a * 2.0).sin();
    0.012 * plates.clamp(-0.6, 0.6) / 0.6 + 0.003 * fine
}

/// The cells whose boxes come within `radius` of `p` (given in the chart of `c0`).
pub fn cells_near(c0: Cell, p: &V4, radius: f64) -> Vec<Cell> {
    let (start, m) = locate(c0, p);
    let ph = to_half(&m.apply(p));
    cells_from(c0, p, |n| cell_dist(ph, start, n) < radius)
}

/// The cell `p` is in (given in the chart of `c0`) and all that `wanted` ones lead to
/// from there, nearest neighbours first.
pub fn cells_from(c0: Cell, p: &V4, wanted: impl Fn(Cell) -> bool) -> Vec<Cell> {
    let (start, _) = locate(c0, p);
    let mut seen: HashSet<Cell> = HashSet::new();
    let mut out = vec![];
    let mut queue = VecDeque::new();
    seen.insert(start);
    queue.push_back(start);
    while let Some(c) = queue.pop_front() {
        out.push(c);
        let mut nb: Vec<Cell> = vec![c.parent()];
        for a in -1..=1 {
            for b in -1..=1 {
                if a != 0 || b != 0 {
                    nb.push(c.offset(a, b));
                }
            }
        }
        for a in 0..2 {
            for b in 0..2 {
                nb.push(Cell::new(2 * c.i + a, 2 * c.j + b, c.k - 1));
            }
        }
        for n in nb {
            if seen.insert(n) && wanted(n) {
                queue.push_back(n);
            }
        }
        if out.len() > 4000 {
            break;
        }
    }
    out
}

/// The capsules indexed for `cell`, in its chart.
fn caps_of(
    by_cell: &HashMap<Cell, Vec<(Cell, u32)>>,
    solids: &HashMap<Cell, Arc<Solid>>,
    cell: Cell,
) -> Vec<Capsule> {
    let mut caps = vec![];
    if let Some(whole) = solids.get(&block_of(cell, SLOT)).and_then(|t| t.whole()) {
        return vec![whole.transformed(&chart_map(block_of(cell, SLOT), cell))];
    }
    if let Some(list) = by_cell.get(&cell) {
        let mut maps: HashMap<Cell, M4> = HashMap::new();
        for (slot, ci) in list {
            if let Some(t) = solids.get(slot) {
                let m = *maps.entry(*slot).or_insert_with(|| chart_map(*slot, cell));
                caps.push(t.caps[*ci as usize].transformed(&m));
            }
        }
    }
    caps
}

/// Which capsules can affect which cells, cached per-cell fields, and the baked
/// edits.
#[derive(Default)]
pub struct FieldIndex {
    /// How far from a capsule its influence is tracked (R): covers the blend, bark
    /// and the distance the player's sphere traces step through.
    pub margin: f64,
    by_cell: HashMap<Cell, Vec<(Cell, u32)>>,
    indexed: HashSet<Cell>,
    cache: HashMap<Cell, Arc<CellField>>,
    /// The edits, baked per cell.
    bake: Baker,
}

impl FieldIndex {
    pub fn new(margin: f64) -> FieldIndex {
        let (level, band) = crate::bake::bake_grid(&crate::params::WorldParams::default());
        FieldIndex {
            margin,
            bake: Baker::new(level, band),
            ..Default::default()
        }
    }
    /// Set the baking grid (see `bake::bake_grid`).
    pub fn set_bake_grid(&mut self, level: u8, band: f64) {
        if (level, band) != (self.bake.level, self.bake.band) {
            self.bake.set_grid(level, band);
            self.cache.clear();
        }
    }
    pub fn bake_level(&self) -> u8 {
        self.bake.level
    }
    /// Add an edit, baked now. Returns the cells whose field changed.
    pub fn push_edit(&mut self, solids: &HashMap<Cell, Arc<Solid>>, op: EditOp) -> Vec<Cell> {
        let by_cell = &self.by_cell;
        let mut base = |c: Cell| CellField {
            cell: c,
            caps: caps_of(by_cell, solids, c),
            edits: None,
        };
        let cells = self.bake.push(op, Some(&mut base));
        self.invalidate(&cells);
        cells
    }
    /// Add an edit, baked when its cells are next read (loading a save).
    pub fn push_edit_later(&mut self, op: EditOp) {
        let cells = self.bake.push(op, None);
        self.invalidate(&cells);
    }
    pub fn clear_edits(&mut self) {
        self.bake.clear();
        self.cache.clear();
    }
    /// Grid points baked so far (a measure of edit work, for tests).
    pub fn baked_points(&self) -> usize {
        self.bake.points
    }
    pub fn edit_count(&self) -> usize {
        self.bake.len()
    }
    pub fn is_indexed(&self, slot: Cell) -> bool {
        self.indexed.contains(&slot)
    }
    /// Index a solid's capsules. Returns the cells whose field changed.
    pub fn add_solid(&mut self, solid: &Solid) -> Vec<Cell> {
        if !self.indexed.insert(solid.slot) {
            return vec![];
        }
        if solid.whole().is_some() {
            // `caps_of` finds it; only what was read too early is out of date
            let mut touched: Vec<Cell> = self.cache.keys().cloned().collect();
            touched.retain(|c| block_of(*c, SLOT) == solid.slot);
            self.invalidate(&touched);
            self.bake.changed(&touched);
            return touched;
        }
        let mut touched: HashSet<Cell> = HashSet::new();
        for (ci, c) in solid.caps.iter().enumerate() {
            let (mid, rb) = c.bound();
            for cell in cells_near(solid.slot, &mid, rb + self.margin) {
                self.by_cell
                    .entry(cell)
                    .or_default()
                    .push((solid.slot, ci as u32));
                touched.insert(cell);
            }
        }
        let touched: Vec<Cell> = touched.into_iter().collect();
        self.invalidate(&touched);
        self.bake.changed(&touched);
        touched
    }
    pub fn remove_solid(&mut self, slot: Cell) {
        if !self.indexed.remove(&slot) {
            return;
        }
        let mut changed = vec![];
        self.by_cell.retain(|cell, v| {
            let before = v.len();
            v.retain(|(s, _)| *s != slot);
            if v.len() != before {
                changed.push(*cell);
            }
            !v.is_empty()
        });
        self.invalidate(&changed);
        self.bake.changed(&changed);
    }
    pub fn invalidate(&mut self, cells: &[Cell]) {
        for c in cells {
            self.cache.remove(c);
        }
    }
    /// The field of one cell, built on first use.
    pub fn cell_field(&mut self, solids: &HashMap<Cell, Arc<Solid>>, cell: Cell) -> Arc<CellField> {
        if let Some(f) = self.cache.get(&cell) {
            return f.clone();
        }
        let mut f = CellField {
            cell,
            caps: caps_of(&self.by_cell, solids, cell),
            edits: None,
        };
        f.edits = self.bake.get(cell, &f).filter(|e| e.bricks() > 0);
        let f = Arc::new(f);
        self.cache.insert(cell, f.clone());
        f
    }
    /// Field value at a point given in the chart of `cell` (any position).
    pub fn eval(&mut self, solids: &HashMap<Cell, Arc<Solid>>, cell: Cell, p: &V4) -> f64 {
        let (c, m) = locate(cell, p);
        let q = if c == cell { *p } else { m.apply(p) };
        self.cell_field(solids, c).eval(&q)
    }
    pub fn cached_cells(&self) -> usize {
        self.cache.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::WorldParams;
    use crate::solid::spawn_slot;
    use crate::tree::generate;

    #[test]
    fn field_is_negative_inside_solids_and_positive_outside() {
        let params = WorldParams::default();
        let t = Arc::new(generate(&params, spawn_slot()));
        let mut solids = HashMap::new();
        solids.insert(t.slot, t.clone());
        let mut idx = FieldIndex::new(0.4);
        idx.add_solid(&t);
        let c = t.caps[t.caps.len() / 3];
        let mid = hnorm(&add(&c.a, &c.b));
        let inside = idx.eval(&solids, t.slot, &mid);
        assert!(inside < -0.5 * c.r0.min(c.r1), "inside = {inside}");
        let out_dir = c.n0;
        let outside = idx.eval(&solids, t.slot, &exp_map(&mid, &out_dir, c.r0 + 0.2));
        assert!(outside > 0.1 && outside < 0.3, "outside = {outside}");
    }

    #[test]
    fn same_point_from_neighboring_charts_gives_same_value() {
        let params = WorldParams::default();
        let t = Arc::new(generate(&params, spawn_slot()));
        let mut solids = HashMap::new();
        solids.insert(t.slot, t.clone());
        let mut idx = FieldIndex::new(0.4);
        idx.add_solid(&t);
        let c = t.caps[10];
        let p = exp_map(&c.a, &c.n0, c.r0 * 1.1);
        let (cell, m) = locate(t.slot, &p);
        let q = m.apply(&p);
        // the same point expressed from the parent's chart
        let par = cell.parent();
        let qp = chart_map(cell, par).apply(&q);
        let a = idx.eval(&solids, cell, &q);
        let b = idx.eval(&solids, par, &qp);
        assert!((a - b).abs() < 1e-9, "{a} vs {b}");
    }
}
