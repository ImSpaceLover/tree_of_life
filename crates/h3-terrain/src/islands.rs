//! Small pieces of terrain that a dig cuts loose fall away: they are dug out too.
//!
//! After a dig, the field is sampled on a grid around it. Solid samples connected
//! to the grid's border are attached to the rest of the world; solid pieces not
//! connected to it float. A floating piece is removed only when
//!
//! * the dig is what cut it loose (before the dig it was connected to the border),
//!   so thin twigs that merely look detached at the grid's resolution stay;
//! * it is small (`ISLAND_MAX_M3`);
//! * it is generated terrain, not something the player built with fill.
//!
//! It is removed with dig balls that cover it without reaching any other solid.

use crate::edits::{apply_edit, EditMode, EditOp};
use crate::features;
use crate::field::{CellField, FieldIndex};
use crate::lorentz::*;
use crate::solid::Solid;
use crate::tiling::*;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

/// Largest floating piece removed (m³).
pub const ISLAND_MAX_M3: f64 = 400.0;
/// Most balls used to remove one dig's floating pieces; a piece needing more stays.
const MAX_OPS: usize = 48;
/// The grid reaches this far (m) beyond the dig.
const MARGIN_M: f64 = 8.0;
/// Finest grid spacing (m), and most samples along an edge.
const SPACING_M: f64 = 0.5;
const MAX_GRID: usize = 40;
/// Share of a piece's samples that must be generated terrain.
const GENERATED_SHARE: f64 = 0.9;

struct Grid {
    n: usize,
    h_m: f64,
    center: V4,
    basis: [V4; 3],
    r_meters: f64,
}

impl Grid {
    fn idx(&self, i: usize, j: usize, k: usize) -> usize {
        (i * self.n + j) * self.n + k
    }
    fn coords(&self, id: usize) -> [usize; 3] {
        [id / (self.n * self.n), (id / self.n) % self.n, id % self.n]
    }
    /// Point at grid coordinates `g` (fractional allowed).
    fn point(&self, g: [f64; 3]) -> V4 {
        let mid = (self.n - 1) as f64 / 2.0;
        let s = self.h_m / self.r_meters;
        let mut v = [0.0; 4];
        for (e, x) in self.basis.iter().zip(g) {
            v = lin(&v, 1.0, e, (x - mid) * s);
        }
        let len = mdot(&v, &v).max(0.0).sqrt();
        if len < 1e-15 {
            return self.center;
        }
        exp_map(&self.center, &scale(&v, 1.0 / len), len)
    }
    fn neighbors(&self, id: usize, out: &mut Vec<usize>) {
        out.clear();
        let [i, j, k] = self.coords(id);
        let n = self.n as i64;
        for a in -1i64..=1 {
            for b in -1i64..=1 {
                for c in -1i64..=1 {
                    if a == 0 && b == 0 && c == 0 {
                        continue;
                    }
                    let (x, y, z) = (i as i64 + a, j as i64 + b, k as i64 + c);
                    if x >= 0 && y >= 0 && z >= 0 && x < n && y < n && z < n {
                        out.push(self.idx(x as usize, y as usize, z as usize));
                    }
                }
            }
        }
    }
    fn on_border(&self, id: usize) -> bool {
        self.coords(id).iter().any(|&c| c == 0 || c == self.n - 1)
    }
}

/// An orthonormal basis of the tangent space at `p`.
pub(crate) fn tangent_basis(p: &V4) -> [V4; 3] {
    let mut out: Vec<V4> = vec![];
    for a in 0..4 {
        let mut e = [0.0; 4];
        e[a] = 1.0;
        let mut v = tangent_at(p, &e);
        for b in &out {
            v = orth_to(&v, b);
        }
        if mdot(&v, &v) > 1e-6 {
            out.push(snorm(&v));
        }
        if out.len() == 3 {
            break;
        }
    }
    [out[0], out[1], out[2]]
}

/// Samples connected (26-neighborhood) to the grid border through `solid` samples.
fn reach_from_border(g: &Grid, solid: &[bool]) -> Vec<bool> {
    let mut reach = vec![false; solid.len()];
    let mut queue = VecDeque::new();
    for id in 0..solid.len() {
        if solid[id] && g.on_border(id) {
            reach[id] = true;
            queue.push_back(id);
        }
    }
    let mut nb = Vec::with_capacity(26);
    while let Some(id) = queue.pop_front() {
        g.neighbors(id, &mut nb);
        for &m in &nb {
            if solid[m] && !reach[m] {
                reach[m] = true;
                queue.push_back(m);
            }
        }
    }
    reach
}

/// Cover `voxels` (all labelled `label`) with balls that reach no other solid
/// sample; balls are (grid center, radius in grid steps). False if it cannot.
fn cover(
    g: &Grid,
    voxels: &[usize],
    label: u32,
    labels: &[u32],
    solid: &[bool],
    out: &mut Vec<([f64; 3], f64)>,
) -> bool {
    if out.len() > MAX_OPS {
        return false;
    }
    let pts: Vec<[usize; 3]> = voxels.iter().map(|&v| g.coords(v)).collect();
    let mut lo = [usize::MAX; 3];
    let mut hi = [0usize; 3];
    for p in &pts {
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    let c = [0, 1, 2].map(|a| (lo[a] + hi[a]) as f64 / 2.0);
    let half = [0, 1, 2].map(|a| (hi[a] - lo[a]) as f64 / 2.0);
    // the solid around a sample reaches up to about a step past it
    let rad = (half[0] * half[0] + half[1] * half[1] + half[2] * half[2]).sqrt() + 1.0;
    let n = g.n as f64;
    let inside = (0..3).all(|a| c[a] - rad >= 0.0 && c[a] + rad <= n - 1.0);
    let mut clear = inside;
    if clear {
        let reach = rad + 0.5;
        'scan: for x in (c[0] - reach).floor() as i64..=(c[0] + reach).ceil() as i64 {
            for y in (c[1] - reach).floor() as i64..=(c[1] + reach).ceil() as i64 {
                for z in (c[2] - reach).floor() as i64..=(c[2] + reach).ceil() as i64 {
                    if x < 0
                        || y < 0
                        || z < 0
                        || x >= g.n as i64
                        || y >= g.n as i64
                        || z >= g.n as i64
                    {
                        continue;
                    }
                    let id = g.idx(x as usize, y as usize, z as usize);
                    if !solid[id] || labels[id] == label {
                        continue;
                    }
                    let d2 = (x as f64 - c[0]).powi(2)
                        + (y as f64 - c[1]).powi(2)
                        + (z as f64 - c[2]).powi(2);
                    if d2 <= reach * reach {
                        clear = false;
                        break 'scan;
                    }
                }
            }
        }
    }
    if clear {
        out.push((c, rad));
        return true;
    }
    if voxels.len() == 1 {
        return false;
    }
    // split along the longest side
    let axis = (0..3)
        .max_by(|&a, &b| half[a].partial_cmp(&half[b]).unwrap())
        .unwrap();
    let mut sorted: Vec<(usize, usize)> = voxels
        .iter()
        .zip(&pts)
        .map(|(&v, p)| (p[axis], v))
        .collect();
    sorted.sort_unstable();
    let mid = sorted.len() / 2;
    let a: Vec<usize> = sorted[..mid].iter().map(|x| x.1).collect();
    let b: Vec<usize> = sorted[mid..].iter().map(|x| x.1).collect();
    cover(g, &a, label, labels, solid, out) && cover(g, &b, label, labels, solid, out)
}

/// The dig balls that remove the small floating pieces `op` (not yet applied to
/// `index`) would cut loose. Empty if there are none.
pub fn floating_islands(
    index: &mut FieldIndex,
    solids: &HashMap<Cell, Arc<Solid>>,
    op: &EditOp,
    r_meters: f64,
) -> Vec<EditOp> {
    islands_up_to(index, solids, op, r_meters, ISLAND_MAX_M3)
}

/// The search for loose pieces, with the fields it reads gathered up front so it can
/// run on another thread while the game goes on.
pub struct IslandJob {
    fields: HashMap<Cell, Arc<CellField>>,
    op: EditOp,
    r_meters: f64,
    max_m3: f64,
}

impl IslandJob {
    /// Gather the field before `op` is applied. None when `op` can't cut anything
    /// loose (it fills).
    pub fn prepare(
        index: &mut FieldIndex,
        solids: &HashMap<Cell, Arc<Solid>>,
        op: &EditOp,
        r_meters: f64,
    ) -> Option<IslandJob> {
        Self::prepare_up_to(index, solids, op, r_meters, ISLAND_MAX_M3)
    }
    fn prepare_up_to(
        index: &mut FieldIndex,
        solids: &HashMap<Cell, Arc<Solid>>,
        op: &EditOp,
        r_meters: f64,
        max_m3: f64,
    ) -> Option<IslandJob> {
        if op.mode != EditMode::Dig {
            return None;
        }
        let half_m = (op.radius * r_meters + MARGIN_M).min(40.0);
        let reach = half_m * 3f64.sqrt() / r_meters + 0.002;
        // only the capsules that can reach the sampled cube
        let fields = crate::field::cells_near(op.cell, &op.center, reach)
            .into_iter()
            .map(|c| {
                let f = index.cell_field(solids, c);
                let ctr = hnorm(&chart_map(op.cell, c).apply(&op.center));
                let near = reach + 0.002;
                let caps = f
                    .caps
                    .iter()
                    .filter(|cap| cap.sdf(&ctr) < near + crate::field::BLEND)
                    .cloned()
                    .collect();
                (
                    c,
                    Arc::new(CellField {
                        cell: c,
                        caps,
                        features: features::near(&f.features, &ctr, near),
                        edits: f.edits.clone(),
                        makeup: f.makeup,
                        shine: vec![],
                        fruits: vec![],
                    }),
                )
            })
            .collect();
        Some(IslandJob {
            fields,
            op: *op,
            r_meters,
            max_m3,
        })
    }
    pub fn run(&self) -> Vec<EditOp> {
        islands_in(&self.fields, &self.op, self.r_meters, self.max_m3)
    }
}

fn islands_up_to(
    index: &mut FieldIndex,
    solids: &HashMap<Cell, Arc<Solid>>,
    op: &EditOp,
    r_meters: f64,
    max_m3: f64,
) -> Vec<EditOp> {
    IslandJob::prepare_up_to(index, solids, op, r_meters, max_m3)
        .map(|j| j.run())
        .unwrap_or_default()
}

fn islands_in(
    fields: &HashMap<Cell, Arc<CellField>>,
    op: &EditOp,
    r_meters: f64,
    max_m3: f64,
) -> Vec<EditOp> {
    let half_m = (op.radius * r_meters + MARGIN_M).min(40.0);
    let h_m = SPACING_M.max(2.0 * half_m / (MAX_GRID - 1) as f64);
    let n = ((2.0 * half_m / h_m).ceil() as usize + 1).max(5);
    let center = hnorm(&op.center);
    let g = Grid {
        n,
        h_m,
        center,
        basis: tangent_basis(&center),
        r_meters,
    };
    // sample: before this op, with it, and the generated terrain alone
    let mut locals: HashMap<Cell, Arc<CellField>> = HashMap::new();
    let total = n * n * n;
    let mut solid = vec![false; total];
    let mut pre = vec![false; total];
    let mut generated = vec![false; total];
    for id in 0..total {
        let c = g.coords(id);
        let q = g.point([c[0] as f64, c[1] as f64, c[2] as f64]);
        let (cell, m) = locate(op.cell, &q);
        let ql = m.apply(&q);
        let field = locals.entry(cell).or_insert_with(|| {
            fields.get(&cell).cloned().unwrap_or_else(|| {
                Arc::new(CellField {
                    cell,
                    ..Default::default()
                })
            })
        });
        let base = field.eval_base(&ql);
        let f_pre = field.eval(&ql);
        let f = apply_edit(f_pre, op.sdf_in(cell, &ql), op.mode);
        solid[id] = f < 0.0;
        pre[id] = f_pre < 0.0;
        generated[id] = base < 0.0;
    }
    let reach = reach_from_border(&g, &solid);
    let reach_pre = reach_from_border(&g, &pre);
    // floating pieces
    let mut labels = vec![0u32; total];
    let mut pieces: Vec<Vec<usize>> = vec![];
    let mut nb = Vec::with_capacity(26);
    for id in 0..total {
        if !solid[id] || reach[id] || labels[id] != 0 {
            continue;
        }
        let label = pieces.len() as u32 + 1;
        let mut list = vec![id];
        labels[id] = label;
        let mut k = 0;
        while k < list.len() {
            g.neighbors(list[k], &mut nb);
            for &m in &nb {
                if solid[m] && labels[m] == 0 {
                    labels[m] = label;
                    list.push(m);
                }
            }
            k += 1;
        }
        pieces.push(list);
    }
    let cell_m3 = h_m * h_m * h_m;
    let mut balls: Vec<([f64; 3], f64)> = vec![];
    for (pi, list) in pieces.iter().enumerate() {
        let small = list.len() as f64 * cell_m3 <= max_m3;
        let cut_loose = list.iter().any(|&v| reach_pre[v]);
        let made = list.iter().filter(|&&v| generated[v]).count() as f64
            >= GENERATED_SHARE * list.len() as f64;
        if !(small && cut_loose && made) {
            continue;
        }
        let mut mine = vec![];
        if cover(&g, list, pi as u32 + 1, &labels, &solid, &mut mine)
            && balls.len() + mine.len() <= MAX_OPS
        {
            balls.extend(mine);
        }
    }
    balls
        .into_iter()
        .map(|(c, rad)| EditOp::ball(op.cell, g.point(c), rad * h_m / r_meters, EditMode::Dig))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::WorldParams;
    use crate::solid::spawn_slot;
    use crate::tree::generate;

    fn setup() -> (WorldParams, HashMap<Cell, Arc<Solid>>, FieldIndex) {
        let params = WorldParams::default();
        let t = Arc::new(generate(&params, spawn_slot()));
        let mut solids = HashMap::new();
        solids.insert(t.slot, t.clone());
        let mut index = FieldIndex::new();
        index.add_solid(&t);
        (params, solids, index)
    }

    fn dig(index: &mut FieldIndex, solids: &HashMap<Cell, Arc<Solid>>, op: EditOp) {
        index.push_edit(solids, op);
    }

    /// Six slabs around a 2 m cube deep inside a chain: the first five are dug; the
    /// last, which cuts it loose, is returned undug.
    fn carve_shell(
        index: &mut FieldIndex,
        solids: &HashMap<Cell, Arc<Solid>>,
        slot: Cell,
        c: &V4,
        r_m: f64,
    ) -> EditOp {
        let basis = tangent_basis(c);
        let mut last = None;
        for a in 0..3 {
            for sign in [-1.0, 1.0] {
                let center = exp_map(c, &basis[a], sign * 1.5 / r_m);
                let axes = basis.map(|e| snorm(&tangent_at(&center, &e)));
                let mut half = [2.0 / r_m; 3];
                half[a] = 0.5 / r_m;
                let (cell, m) = locate(slot, &center);
                let op = EditOp::cuboid(
                    cell,
                    m.apply(&center),
                    axes.map(|e| m.apply(&e)),
                    half,
                    EditMode::Dig,
                );
                if let Some(prev) = last {
                    dig(index, solids, prev);
                }
                last = Some(op);
            }
        }
        last.unwrap()
    }

    #[test]
    fn a_piece_cut_loose_falls_away_but_the_rest_stays() {
        let (params, solids, mut index) = setup();
        let r_m = params.r_meters;
        let t = solids[&spawn_slot()].clone();
        let cap = *t
            .caps
            .iter()
            .max_by(|a, b| a.r0.partial_cmp(&b.r0).unwrap())
            .unwrap();
        let mid = hnorm(&add(&cap.a, &cap.b));
        // under the deepest crack in the bark
        let under = cap.r0.min(cap.r1) * (1.0 - crate::bark::most(&cap.grain).1);
        let c = exp_map(&mid, &cap.n0, under - 6.0 / r_m);
        assert!(
            index.eval(&solids, t.slot, &c) < -4.0 / r_m,
            "deep inside the chain"
        );
        // a single slab leaves nothing floating
        let basis = tangent_basis(&c);
        let first = {
            let center = exp_map(&c, &basis[0], 8.0 / r_m);
            let (cell, m) = locate(t.slot, &center);
            EditOp::cuboid(
                cell,
                m.apply(&center),
                basis.map(|e| m.apply(&snorm(&tangent_at(&center, &e)))),
                [1.0 / r_m; 3],
                EditMode::Dig,
            )
        };
        assert!(
            floating_islands(&mut index, &solids, &first, r_m).is_empty(),
            "one dig cuts nothing loose"
        );
        dig(&mut index, &solids, first);
        let op = carve_shell(&mut index, &solids, t.slot, &c, r_m);
        let t0 = std::time::Instant::now();
        let balls = floating_islands(&mut index, &solids, &op, r_m);
        dig(&mut index, &solids, op);
        assert!(
            index.eval(&solids, t.slot, &c) < 0.0,
            "the cube is still there"
        );
        eprintln!("{} balls in {:?}", balls.len(), t0.elapsed());
        assert!(!balls.is_empty(), "the loose cube should be removed");
        for b in &balls {
            dig(&mut index, &solids, *b);
        }
        for e in &basis {
            for sign in [-1.0, 0.0, 1.0] {
                let q = exp_map(&c, e, sign * 0.7 / r_m);
                assert!(index.eval(&solids, t.slot, &q) > 0.0, "the cube is gone");
                // the wood outside the shell stays
                if sign != 0.0 {
                    let out = exp_map(&c, e, sign * 3.2 / r_m);
                    assert!(
                        index.eval(&solids, t.slot, &out) < 0.0,
                        "the wood around stays"
                    );
                }
            }
        }
    }

    #[test]
    fn big_loose_pieces_stay() {
        let (params, solids, mut index) = setup();
        let r_m = params.r_meters;
        let t = solids[&spawn_slot()].clone();
        let cap = *t
            .caps
            .iter()
            .max_by(|a, b| a.r0.partial_cmp(&b.r0).unwrap())
            .unwrap();
        let mid = hnorm(&add(&cap.a, &cap.b));
        // with 6 m of wood around it, also where the bark has a deep crack
        let down = |m: i32| exp_map(&mid, &cap.n0, cap.r0.min(cap.r1) - m as f64 / r_m);
        let deep = |c: &V4| index.eval(&solids, t.slot, c) * r_m < -6.0;
        let c = (0..100).map(down).find(deep).unwrap();
        let op = carve_shell(&mut index, &solids, t.slot, &c, r_m);
        // the same 8 m³ cube, judged against a 4 m³ limit, is too big to remove
        assert!(islands_up_to(&mut index, &solids, &op, r_m, 4.0).is_empty());
        assert!(!islands_up_to(&mut index, &solids, &op, r_m, 20.0).is_empty());
    }

    #[test]
    fn player_built_floating_blobs_stay() {
        let (params, solids, mut index) = setup();
        let r_m = params.r_meters;
        let t = solids[&spawn_slot()].clone();
        let cap = t.caps[t.caps.len() / 2];
        // a fill blob 6 m out from a chain, attached to it by nothing; dig a notch in it
        let blob = exp_map(&cap.a, &cap.n0, cap.r0 + 8.0 / r_m);
        let (c, m) = locate(t.slot, &blob);
        dig(
            &mut index,
            &solids,
            EditOp::ball(c, m.apply(&blob), 2.0 / r_m, EditMode::Fill),
        );
        let notch = exp_map(&blob, &cap.n0, 2.0 / r_m);
        let (c2, m2) = locate(t.slot, &notch);
        let op = EditOp::ball(c2, m2.apply(&notch), 0.8 / r_m, EditMode::Dig);
        assert!(floating_islands(&mut index, &solids, &op, r_m).is_empty());
    }
}
