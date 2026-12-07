//! The terrain's signed distance field: a smooth union of the trees' tapered
//! capsules, with bark relief, then the edit layer applied in order.
//!
//! The field is a pure function of position. Each cell gets a cached `CellField`
//! holding every capsule and edit that can affect it, already transformed into the
//! cell's chart, so evaluation is cheap and can run on worker threads.

use crate::edits::{apply_edit, solid_sdf, EditLayer, EditMode, Shape};
use crate::lorentz::*;
use crate::tiling::*;
use crate::tree::{Capsule, Tree};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

/// Largest smooth-union radius (R).
pub const BLEND: f64 = 0.04;
/// The tube shader's bark pattern darkens by 0.8..1.0; voxel bark takes its average.
pub const TUBE_BARK_SHADE: f32 = 0.9;
/// Value returned far from everything.
pub const FAR: f64 = 4.0;

#[inline]
fn smin(a: f64, b: f64, k: f64) -> f64 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

/// An edit in a cell's chart.
#[derive(Clone, Copy, Debug)]
pub struct LocalOp {
    pub center: V4,
    /// Bounding radius (the ball's radius for a ball).
    pub radius: f64,
    pub mode: EditMode,
    pub shape: Shape,
}

#[derive(Clone, Debug, Default)]
pub struct CellField {
    pub cell: Cell,
    pub caps: Vec<Capsule>,
    pub ops: Vec<LocalOp>,
}

impl CellField {
    /// Signed distance at `p`, given in this cell's chart.
    pub fn eval(&self, p: &V4) -> f64 {
        let mut f = self.eval_base(p);
        for op in &self.ops {
            f = apply_edit(f, solid_sdf(&op.center, op.radius, &op.shape, p), op.mode);
        }
        f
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
            if g < 0.05 + 0.1 * r {
                g -= r * bark(c, p, t);
            }
            let k = (0.35 * r).clamp(0.002, BLEND);
            f = smin(f, g, k);
        }
        f
    }
    /// Bark color at `p`: that of the nearest branch's tube mesh (its radius and the
    /// tree's tint, darkened like the tube's average bark pattern), so voxel terrain
    /// and tubes match. None when there are no branches.
    pub fn bark_color(&self, p: &V4) -> Option<[f32; 3]> {
        let mut best: Option<(f64, &crate::tree::Capsule)> = None;
        for c in &self.caps {
            let d = c.sdf(p);
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, c));
            }
        }
        let (_, c) = best?;
        let (_, t, _) = c.closest(p);
        Some(crate::mesh::bark_color(c.radius_at(t), c.tint).map(|x| x * TUBE_BARK_SHADE))
    }
    /// Distance to the nearest capsule surface, ignoring blending, bark and edits.
    /// Cheap lower bound used to skip empty space.
    pub fn rough(&self, p: &V4) -> f64 {
        let mut f = FAR;
        for c in &self.caps {
            f = f.min(c.sdf(p));
        }
        f
    }
}

/// Bark relief as a fraction of the radius: plates and cracks in the branch's own
/// coordinates (arc length along it, angle around it), so it follows every limb.
#[inline]
fn bark(c: &Capsule, p: &V4, t: f64) -> f64 {
    let a = (c.s0 + t) / c.rref * 1.5;
    let th = mdot(p, &c.m0).atan2(mdot(p, &c.n0));
    let plates = (a * 2.1 + 2.4 * (th * 7.0 + a * 0.6).sin()).sin() * (th * 13.0 + 1.7 * (a * 1.3).sin()).sin();
    let fine = (a * 11.0 + th * 3.0).sin() * (th * 41.0 + a * 2.0).sin();
    0.012 * plates.clamp(-0.6, 0.6) / 0.6 + 0.003 * fine
}

/// The cells whose boxes come within `radius` of `p` (given in the chart of `c0`).
pub fn cells_near(c0: Cell, p: &V4, radius: f64) -> Vec<Cell> {
    let (start, m) = locate(c0, p);
    let q = m.apply(p);
    let ph = to_half(&q);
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
            if seen.insert(n) && cell_dist(ph, start, n) < radius {
                queue.push_back(n);
            }
        }
        if out.len() > 4000 {
            break;
        }
    }
    out
}

/// Which capsules can affect which cells, and cached per-cell fields.
#[derive(Default)]
pub struct FieldIndex {
    /// How far from a capsule its influence is tracked (R): covers the blend, bark
    /// and the distance the player's sphere traces step through.
    pub margin: f64,
    by_cell: HashMap<Cell, Vec<(Cell, u32)>>,
    indexed: HashSet<Cell>,
    cache: HashMap<Cell, Arc<CellField>>,
}

impl FieldIndex {
    pub fn new(margin: f64) -> FieldIndex {
        FieldIndex { margin, ..Default::default() }
    }
    pub fn is_indexed(&self, slot: Cell) -> bool {
        self.indexed.contains(&slot)
    }
    /// Index a tree's capsules. Returns the cells whose field changed.
    pub fn add_tree(&mut self, tree: &Tree) -> Vec<Cell> {
        if !self.indexed.insert(tree.slot) {
            return vec![];
        }
        let mut touched: HashSet<Cell> = HashSet::new();
        for (ci, c) in tree.caps.iter().enumerate() {
            let (mid, rb) = c.bound();
            for cell in cells_near(tree.slot, &mid, rb + self.margin) {
                self.by_cell.entry(cell).or_default().push((tree.slot, ci as u32));
                touched.insert(cell);
            }
        }
        for c in &touched {
            self.cache.remove(c);
        }
        touched.into_iter().collect()
    }
    pub fn remove_tree(&mut self, slot: Cell) {
        if !self.indexed.remove(&slot) {
            return;
        }
        self.by_cell.retain(|cell, v| {
            let before = v.len();
            v.retain(|(s, _)| *s != slot);
            if v.len() != before {
                self.cache.remove(cell);
            }
            !v.is_empty()
        });
    }
    pub fn invalidate(&mut self, cells: &[Cell]) {
        for c in cells {
            self.cache.remove(c);
        }
    }
    /// The field of one cell, built on first use.
    pub fn cell_field(&mut self, trees: &HashMap<Cell, Arc<Tree>>, edits: &EditLayer, cell: Cell) -> Arc<CellField> {
        if let Some(f) = self.cache.get(&cell) {
            return f.clone();
        }
        let mut caps = vec![];
        if let Some(list) = self.by_cell.get(&cell) {
            let mut maps: HashMap<Cell, M4> = HashMap::new();
            for (slot, ci) in list {
                if let Some(t) = trees.get(slot) {
                    let m = *maps.entry(*slot).or_insert_with(|| chart_map(*slot, cell));
                    caps.push(t.caps[*ci as usize].transformed(&m));
                }
            }
        }
        let ops = edits.local_ops(cell);
        let f = Arc::new(CellField { cell, caps, ops });
        self.cache.insert(cell, f.clone());
        f
    }
    /// Field value at a point given in the chart of `cell` (any position).
    pub fn eval(&mut self, trees: &HashMap<Cell, Arc<Tree>>, edits: &EditLayer, cell: Cell, p: &V4) -> f64 {
        let (c, m) = locate(cell, p);
        let q = if c == cell { *p } else { m.apply(p) };
        self.cell_field(trees, edits, c).eval(&q)
    }
    pub fn cached_cells(&self) -> usize {
        self.cache.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::WorldParams;
    use crate::tree::{generate, spawn_slot};

    #[test]
    fn field_is_negative_inside_limbs_and_positive_outside() {
        let params = WorldParams::default();
        let t = Arc::new(generate(&params, spawn_slot()));
        let mut trees = HashMap::new();
        trees.insert(t.slot, t.clone());
        let mut idx = FieldIndex::new(0.4);
        idx.add_tree(&t);
        let edits = EditLayer::default();
        let c = t.caps[t.caps.len() / 3];
        let mid = hnorm(&add(&c.a, &c.b));
        let inside = idx.eval(&trees, &edits, t.slot, &mid);
        assert!(inside < -0.5 * c.r0.min(c.r1), "inside = {inside}");
        let out_dir = c.n0;
        let outside = idx.eval(&trees, &edits, t.slot, &exp_map(&mid, &out_dir, c.r0 + 0.2));
        assert!(outside > 0.1 && outside < 0.3, "outside = {outside}");
    }

    #[test]
    fn same_point_from_neighboring_charts_gives_same_value() {
        let params = WorldParams::default();
        let t = Arc::new(generate(&params, spawn_slot()));
        let mut trees = HashMap::new();
        trees.insert(t.slot, t.clone());
        let mut idx = FieldIndex::new(0.4);
        idx.add_tree(&t);
        let edits = EditLayer::default();
        let c = t.caps[10];
        let p = exp_map(&c.a, &c.n0, c.r0 * 1.1);
        let (cell, m) = locate(t.slot, &p);
        let q = m.apply(&p);
        // the same point expressed from the parent's chart
        let par = cell.parent();
        let qp = chart_map(cell, par).apply(&q);
        let a = idx.eval(&trees, &edits, cell, &q);
        let b = idx.eval(&trees, &edits, par, &qp);
        assert!((a - b).abs() < 1e-9, "{a} vs {b}");
    }
}
