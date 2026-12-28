//! Voxel terrain: octree nodes inside each cell's chart, sampled from the field and
//! meshed with marching cubes.
//!
//! * Sampling is uniform in `(u, v, τ = log2 w)` of the cell chart, so a cell is the
//!   unit cube. A node at level `L` covers `1/2^L` of it along each axis and holds
//!   `N³` cubes.
//! * **Seam ownership:** every sample point is moved to its canonical owner cell (the
//!   one containing it, faces belonging to the low side) and evaluated in that cell's
//!   chart. Two nodes that share a point therefore get bit-identical values, so
//!   same-resolution neighbors produce identical boundary vertices.
//! * Where resolutions differ (LOD changes, and every vertical cell boundary, where
//!   the binary tiling always meets 2:1), skirts hide the cracks.
//! * The case table is generated at startup by walking each cube's faces with a
//!   face-consistent rule for ambiguous faces, so adjacent cubes always agree.

use crate::features;
use crate::field::{CellField, OnBark, BLEND};
use crate::lorentz::*;
use crate::mesh::{MeshData, MAT_VOXEL, MAT_VOXEL_RIDGES};
use crate::shine::{self, Shine};
use crate::tiling::*;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

/// Cubes per node edge in tests and tools.
pub const N: usize = 16;
/// Cubes per terrain chunk edge in the game: big chunks keep the number of meshes
/// (and draw calls) low.
pub const CHUNK_N: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeKey {
    pub cell: Cell,
    pub level: u8,
    pub x: u32,
    pub y: u32,
    pub z: u32,
}

impl NodeKey {
    pub fn root(cell: Cell) -> NodeKey {
        NodeKey {
            cell,
            level: 0,
            x: 0,
            y: 0,
            z: 0,
        }
    }
    pub fn children(&self) -> [NodeKey; 8] {
        let mut out = [*self; 8];
        for (n, o) in out.iter_mut().enumerate() {
            o.level = self.level + 1;
            o.x = self.x * 2 + (n & 1) as u32;
            o.y = self.y * 2 + ((n >> 1) & 1) as u32;
            o.z = self.z * 2 + ((n >> 2) & 1) as u32;
        }
        out
    }
    pub fn parent(&self) -> Option<NodeKey> {
        if self.level == 0 {
            return None;
        }
        Some(NodeKey {
            cell: self.cell,
            level: self.level - 1,
            x: self.x / 2,
            y: self.y / 2,
            z: self.z / 2,
        })
    }
    /// Whether `other` lies inside this node (or is it).
    pub fn contains(&self, other: &NodeKey) -> bool {
        if other.cell != self.cell || other.level < self.level {
            return false;
        }
        let s = other.level - self.level;
        other.x >> s == self.x && other.y >> s == self.y && other.z >> s == self.z
    }
    /// (u0, v0, τ0, size) in the cell chart.
    pub fn extent(&self) -> (f64, f64, f64, f64) {
        let s = 1.0 / (1u64 << self.level) as f64;
        (self.x as f64 * s, self.y as f64 * s, self.z as f64 * s, s)
    }
    /// Exact distance from half-space point `ph` (cell chart) to the node's box.
    pub fn dist(&self, ph: [f64; 3]) -> f64 {
        let (u0, v0, t0, s) = self.extent();
        box_dist(ph, u0, v0, s, 2f64.powf(t0), 2f64.powf(t0 + s))
    }
    /// A geodesic radius bounding the node, around `center()`.
    pub fn radius(&self) -> f64 {
        let (u0, v0, t0, s) = self.extent();
        let c = self.center();
        let mut r: f64 = 0.0;
        for n in 0..8 {
            let p = to_h(
                u0 + s * (n & 1) as f64,
                v0 + s * ((n >> 1) & 1) as f64,
                2f64.powf(t0 + s * ((n >> 2) & 1) as f64),
            );
            r = r.max(hdist(&c, &p));
        }
        r
    }
    pub fn center(&self) -> V4 {
        let (u0, v0, t0, s) = self.extent();
        to_h(u0 + 0.5 * s, v0 + 0.5 * s, 2f64.powf(t0 + 0.5 * s))
    }
}

/// The cells whose fields a node of `cell` may read (canonical owners of its samples).
pub fn owner_cells(cell: Cell) -> Vec<Cell> {
    let p = cell.parent();
    vec![
        cell,
        cell.offset(1, 0),
        cell.offset(0, 1),
        cell.offset(1, 1),
        p,
        p.offset(1, 0),
        p.offset(0, 1),
        p.offset(1, 1),
    ]
}

/// Move chart coordinates `(u, v, τ)` of `cell` into the owner cell, where all three lie
/// in `[0, 1)`. Only needs the upper faces (u = 1, v = 1, τ = 1) since nodes sample
/// inside their cell's closed box. Exact in dyadic arithmetic.
pub fn canonical(cell: Cell, mut u: f64, mut v: f64, mut t: f64) -> (Cell, f64, f64, f64) {
    let mut c = cell;
    for _ in 0..4 {
        if t >= 1.0 {
            u = (u + (c.i & 1) as f64) * 0.5;
            v = (v + (c.j & 1) as f64) * 0.5;
            t -= 1.0;
            c = c.parent();
        }
        if u >= 1.0 {
            u -= 1.0;
            c = c.offset(1, 0);
        }
        if v >= 1.0 {
            v -= 1.0;
            c = c.offset(0, 1);
        }
        if u < 1.0 && v < 1.0 && t < 1.0 {
            break;
        }
    }
    (c, u, v, t)
}

/// Everything a meshing job needs, independent of the world (so it can run anywhere).
#[derive(Clone)]
pub struct NodeJob {
    pub key: NodeKey,
    pub fields: Arc<HashMap<Cell, Arc<CellField>>>,
    /// Cubes per edge.
    pub n: usize,
    /// Skirt depth as a fraction of the cube size.
    pub skirt: f64,
    pub color: [f32; 3],
    /// Depths (R) inside the generated terrain where sky light starts to fade and is
    /// gone. Caves only exist where the player dug, so depth below the original
    /// surface says how enclosed a point is. (0, 0) disables it.
    pub cave: (f64, f64),
    /// Whether you see through what is clear, to the wood behind it.
    pub see_through: bool,
}

// Cube corner n has offset (n&1, (n>>1)&1, (n>>2)&1). Edges as corner pairs.
pub const EDGES: [(usize, usize); 12] = [
    (0, 1),
    (2, 3),
    (4, 5),
    (6, 7),
    (0, 2),
    (1, 3),
    (4, 6),
    (5, 7),
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
];
// Faces as corner cycles (in order around the face).
const FACES: [[usize; 4]; 6] = [
    [0, 2, 6, 4],
    [1, 3, 7, 5],
    [0, 1, 5, 4],
    [2, 3, 7, 6],
    [0, 1, 3, 2],
    [4, 5, 7, 6],
];

fn edge_of(a: usize, b: usize) -> usize {
    EDGES
        .iter()
        .position(|&(x, y)| (x == a && y == b) || (x == b && y == a))
        .unwrap()
}

/// For each of the 256 sign cases, polygons as cycles of edge indices.
pub fn case_table() -> &'static Vec<Vec<Vec<usize>>> {
    static T: OnceLock<Vec<Vec<Vec<usize>>>> = OnceLock::new();
    T.get_or_init(|| {
        let mut table = Vec::with_capacity(256);
        for case in 0..256usize {
            let inside = |c: usize| (case >> c) & 1 == 1;
            let mut segs: Vec<(usize, usize)> = vec![];
            for f in FACES.iter() {
                let e: Vec<usize> = (0..4).map(|i| edge_of(f[i], f[(i + 1) % 4])).collect();
                let crossed: Vec<usize> = (0..4)
                    .filter(|&i| inside(f[i]) != inside(f[(i + 1) % 4]))
                    .collect();
                match crossed.len() {
                    2 => segs.push((e[crossed[0]], e[crossed[1]])),
                    4 => {
                        // Ambiguous face: keep the inside corners separated. The choice
                        // depends only on the face, so both cubes sharing it agree.
                        if inside(f[0]) {
                            segs.push((e[3], e[0]));
                            segs.push((e[1], e[2]));
                        } else {
                            segs.push((e[0], e[1]));
                            segs.push((e[2], e[3]));
                        }
                    }
                    _ => {}
                }
            }
            // chain segments into cycles
            let mut polys = vec![];
            let mut used = vec![false; segs.len()];
            for s0 in 0..segs.len() {
                if used[s0] {
                    continue;
                }
                used[s0] = true;
                let mut poly = vec![segs[s0].0];
                let mut cur = segs[s0].1;
                while cur != poly[0] {
                    poly.push(cur);
                    let next = (0..segs.len())
                        .find(|&k| !used[k] && (segs[k].0 == cur || segs[k].1 == cur));
                    match next {
                        Some(k) => {
                            used[k] = true;
                            cur = if segs[k].0 == cur {
                                segs[k].1
                            } else {
                                segs[k].0
                            };
                        }
                        None => break,
                    }
                }
                polys.push(poly);
            }
            table.push(polys);
        }
        table
    })
}

/// Point of the cell chart at grid coordinates (u, v, τ).
#[inline]
fn point(u: f64, v: f64, t: f64) -> V4 {
    to_h(u, v, 2f64.powf(t))
}

/// Tangent vector at (u, v, τ) for a gradient given in grid coordinates.
fn grad_to_normal(u: f64, v: f64, t: f64, g: [f64; 3]) -> V4 {
    let z = 2f64.powf(t);
    let l2 = std::f64::consts::LN_2;
    // raise the index with the inverse metric of (u, v, τ): diag(z², z², 1/ln2²)
    let n = [z * z * g[0], z * z * g[1], g[2] / (l2 * l2)];
    let s = u * u + v * v + z * z;
    let dx = [1.0 / z, 0.0, u / z, u / z];
    let dy = [0.0, 1.0 / z, v / z, v / z];
    let dz = [
        -u / (z * z),
        -v / (z * z),
        (2.0 * z * z - s + 1.0) / (2.0 * z * z),
        (2.0 * z * z - s - 1.0) / (2.0 * z * z),
    ];
    let dt = scale(&dz, z * l2);
    let w = add(
        &add(&scale(&dx, n[0]), &scale(&dy, n[1])),
        &scale(&dt, n[2]),
    );
    let p = point(u, v, t);
    snorm(&tangent_at(&p, &w))
}

/// Whether a node can contain surface: the field's bounds over it, or edits in it. If you
/// `see_through` what is clear, it can also be the wall behind that.
pub fn node_may_have_surface(
    fields: &HashMap<Cell, Arc<CellField>>,
    key: &NodeKey,
    see_through: bool,
) -> bool {
    let Some(f) = fields.get(&key.cell) else {
        return false;
    };
    if f.edits
        .as_ref()
        .is_some_and(|e| e.touches_node(key.level, key.x, key.y, key.z))
    {
        return true;
    }
    // chunks on a cell's border also read their neighbours' capsules, which come in
    // another order there: a little more room for what that does to blending
    let (mid, r) = (key.center(), key.radius() + 0.002);
    let (lo, hi) = f.bounds(&mid, r);
    if hi < 0.0 && see_through {
        // Whether it can be seen now doesn't matter: digging next to it may open it, and
        // would not make this node anew.
        let (u, v, t, s) = key.extent();
        return f.clear_across([u, v, t], [u + s, v + s, t + s], -hi, (&mid, r));
    }
    lo <= 0.0 && hi >= 0.0
}

/// Where it begins to get dark in the wood and where it is, as deep as that (R).
pub fn cave(r_meters: f64) -> (f64, f64) {
    (2.0 / r_meters, 14.0 / r_meters)
}

/// How open to the sky a place is that lies so `deep` in the generated terrain (R): 1
/// outside, 0 in deep caves. For `cave` see there;
/// (0, 0) is nowhere.
pub fn openness(deep: f64, cave: (f64, f64)) -> f64 {
    if cave.1 <= 0.0 {
        return 1.0;
    }
    let x = ((deep - cave.0) / (cave.1 - cave.0)).clamp(0.0, 1.0);
    1.0 - x * x * (3.0 - 2.0 * x)
}

/// Tell each vertex of `tris` where on its branch it is, so the shader can draw the bark.
/// All corners of a triangle must be on one branch, and on one side of the line where its
/// turns begin again: where they aren't, some get a second vertex.
fn lay_bark(
    m: &mut MeshData,
    tris: &mut [[(i32, u8); 3]],
    places: &[(Cell, V4, Option<OnBark>)],
    fields: &HashMap<Cell, CellField>,
) {
    let ex = |b: &OnBark, mat: f32| {
        let along = 1.5 * b.along as f32;
        [along, b.turn as f32, mat, b.r as f32, b.run as f32]
    };
    for (e, (.., on)) in m.ex.iter_mut().zip(places) {
        if let Some(b) = on {
            *e = ex(b, e[2]);
        }
    }
    let mut more: HashMap<(i32, u64, i32), i32> = HashMap::new();
    for t in tris {
        let on = t.map(|v| places[v.0 as usize].2);
        let bark = |i: &usize| m.ex[t[*i].0 as usize][2] == MAT_VOXEL_RIDGES;
        // no bark on it, no matter where it is
        let Some(first) = (0..3).find(bark).and_then(|i| on[i]) else {
            continue;
        };
        for (v, on) in t.iter_mut().zip(on) {
            let (cell, p, _) = &places[v.0 as usize];
            let same = on.filter(|b| b.chain == first.chain);
            let there = || fields.get(cell)?.on_chain(p, first.chain);
            let Some(mut b) = same.or_else(there) else {
                continue;
            };
            let turns = (first.turn - b.turn).round();
            if same.is_some() && turns == 0.0 {
                continue;
            }
            b.turn += turns;
            let key = (v.0, b.chain, turns as i32);
            v.0 = *more.entry(key).or_insert_with(|| {
                let old = v.0 as usize;
                m.pos.push(m.pos[old]);
                m.nor.push(m.nor[old]);
                m.col.push(m.col[old]);
                m.inner.push(m.inner[old]);
                m.lit.push(m.lit[old]);
                m.ex.push(ex(&b, m.ex[old][2]));
                m.pos.len() as i32 - 1
            });
        }
    }
}

/// Mesh one node. Vertices are in the node's cell chart.
pub fn mesh_node(job: &NodeJob) -> MeshData {
    mesh_dug(job, None)
}

/// What the generated terrain is at each sample of a chunk, once somebody has asked. That
/// is most of the work of making one, and digging leaves it as it is.
pub type Undug = OnceLock<Vec<f64>>;

/// [`mesh_node`] for a chunk that somebody digs in: `undug` is kept from one scoop to the
/// next.
pub fn mesh_dug(job: &NodeJob, undug: Option<&Undug>) -> MeshData {
    mesh_sampled(job, undug, true)
}

/// Samples per side of a block that is looked at as a whole.
const BLOCK: usize = 4;
/// Samples this many voxels from any surface are not worth an exact number: only those next
/// to one that touches it shape a triangle.
const PLAIN: f64 = 4.0;

/// [`mesh_dug`]. With `skip` it takes the samples far from any surface together, which
/// changes nothing.
fn mesh_sampled(job: &NodeJob, undug: Option<&Undug>, skip: bool) -> MeshData {
    let n = job.n;
    let key = job.key;
    let (u0, v0, t0, s) = key.extent();
    let h = s / n as f64;
    let n1 = n + 1;
    // Keep only the capsules that can reach this node (in each owner's chart).
    let center = key.center();
    let reach = key.radius() + BLEND + 0.03;
    let fields: HashMap<Cell, CellField> = job
        .fields
        .iter()
        .map(|(c, f)| {
            let ctr = if *c == key.cell {
                center
            } else {
                chart_map(key.cell, *c).apply(&center)
            };
            let caps = f
                .caps
                .iter()
                .filter(|cap| cap.sdf(&ctr) < reach + 0.02 * cap.r0.max(cap.r1))
                .cloned()
                .collect();
            (
                *c,
                CellField {
                    cell: *c,
                    caps,
                    features: features::near(&f.features, &ctr, reach),
                    edits: f.edits.clone(),
                    makeup: f.makeup,
                    shine: f.shine.clone(),
                    fruits: vec![],
                },
            )
        })
        .collect();
    // what shines on it, in its chart
    let mut shine: HashMap<Cell, Shine> = HashMap::new();
    for (slot, s) in fields.values().flat_map(|f| &f.shine) {
        shine.entry(*slot).or_insert_with(|| {
            let mid = chart_map(key.cell, *slot).apply(&center);
            let near = s.near(&mid, key.radius());
            let mut here = near.moved(&chart_map(*slot, key.cell));
            here.glow.retain(|c| {
                let (cell, m) = locate(key.cell, &c.at);
                let field = job.fields.get(&cell);
                field.is_none_or(|f| f.stands(&m.apply(&c.at), &m.apply(&c.up)))
            });
            here
        });
    }
    // half a cell up, a voxel is this wide (R)
    let voxel = 0.7 * h;
    // Where there is something clear, the ground has two surfaces. One is that of all that
    // isn't clear, for which the clear is air like any other, so it has a wall behind it.
    // The other is what is clear where it meets the air. `clear` is how far each sample in
    // the ground is from it: below 0, it is in there.
    let top = [u0 + s, v0 + s, t0 + s];
    let fine = job.see_through && fields.values().any(|f| f.shows_resin(voxel));
    let ran = fine
        && fields.iter().any(|(c, f)| {
            // a little more than the node: bark and wood melt into it
            let mid = chart_map(key.cell, *c).apply(&center);
            f.resin_ran(&mid, key.radius() + 2.0 * voxel)
        });
    // Pockets end at the walls of cells, so those of the neighbours don't matter. Wood too
    // deep down or poorer in resin than the richest here may still have none.
    let pockets = match fields.get(&key.cell) {
        Some(f) if fine => (f.makeup).pockets(key.cell, [u0, v0, t0], top, f.most_resin()),
        _ => vec![],
    };
    // Baked edits of the node's own cell, if its samples are points of their grid:
    // sample i is grid point (origin + i)·step.
    let baked = fields
        .get(&key.cell)
        .and_then(|f| f.edits.as_ref())
        .and_then(|e| {
            let per = (1u64 << key.level) * n as u64;
            (e.n as u64 >= per && (e.n as u64).is_multiple_of(per))
                .then(|| (e, (e.n as u64 / per) as u32))
        });
    // samples: edited values from the own cell's grid, the rest evaluated in the
    // chart of their canonical owner cell
    let mut val = vec![0f64; n1 * n1 * n1];
    let at = |i: usize, j: usize, k: usize| i + n1 * (j + n1 * k);
    let origin = [key.x * n as u32, key.y * n as u32, key.z * n as u32];
    // the sample's place in the chart of the cell that owns it
    let owned = |i: usize, j: usize, k: usize| {
        let (u, v, t) = (u0 + h * i as f64, v0 + h * j as f64, t0 + h * k as f64);
        let (c, u, v, t) = canonical(key.cell, u, v, t);
        (fields.get(&c), point(u, v, t))
    };
    let grown = |i: usize, j: usize, k: usize| match owned(i, j, k) {
        (Some(f), p) => f.eval_base(&p),
        _ => crate::field::FAR,
    };
    // What to take for all samples of a block, from `lo` up to but without `hi`, if it is
    // far from any surface. Behind what is clear the depth of the ground matters.
    let plain_block = |lo: [usize; 3], hi: [usize; 3]| {
        let f = fields.get(&key.cell).filter(|_| skip)?;
        let start = [u0, v0, t0];
        if (0..3).any(|a| start[a] + h * (hi[a] - 1) as f64 >= 1.0) {
            return None; // the neighbour's
        }
        let place = |x: [f64; 3]| point(u0 + h * x[0], v0 + h * x[1], t0 + h * x[2]);
        let mid = std::array::from_fn(|a| 0.5 * (lo[a] + hi[a] - 1) as f64);
        let mid = place(mid);
        let far = (0..8).map(|c| {
            let side = |a: usize| if c >> a & 1 == 0 { lo[a] } else { hi[a] - 1 };
            hdist(
                &mid,
                &place([side(0) as f64, side(1) as f64, side(2) as f64]),
            )
        });
        let (least, most) = f.bounds(&mid, 1.05 * far.fold(0.0, f64::max));
        let enough = PLAIN * 2.0 * voxel;
        if least > enough {
            Some(least)
        } else {
            (most < -enough && !ran && pockets.is_empty()).then_some(most)
        }
    };
    // the generated terrain at every sample
    let all_grown = || {
        let mut all = vec![0f64; n1 * n1 * n1];
        let blocks = |k| (0..n1).step_by(BLOCK).map(move |j| (j, k));
        for (bj, bk) in (0..n1).step_by(BLOCK).flat_map(blocks) {
            for bi in (0..n1).step_by(BLOCK) {
                let end = |b: usize| (b + BLOCK).min(n1);
                let plain = plain_block([bi, bj, bk], [end(bi), end(bj), end(bk)]);
                for k in bk..end(bk) {
                    for j in bj..end(bj) {
                        for i in bi..end(bi) {
                            all[at(i, j, k)] = plain.unwrap_or_else(|| grown(i, j, k));
                        }
                    }
                }
            }
        }
        all
    };
    let kept: Vec<f64>;
    let undug: Option<&Vec<f64>> = match undug {
        _ if baked.is_none() && fields.get(&key.cell).is_some_and(|f| f.edits.is_some()) => None,
        Some(u) => Some(u.get_or_init(all_grown)),
        None => {
            kept = all_grown();
            Some(&kept)
        }
    };
    for k in 0..n1 {
        for j in 0..n1 {
            for i in 0..n1 {
                let dug = baked.and_then(|(e, step)| {
                    e.get(
                        (origin[0] + i as u32) * step,
                        (origin[1] + j as u32) * step,
                        (origin[2] + k as u32) * step,
                    )
                });
                val[at(i, j, k)] = match (dug, undug) {
                    (Some(x), _) => x,
                    (_, Some(u)) => u[at(i, j, k)],
                    // edits on a finer grid than its samples
                    _ => match owned(i, j, k) {
                        (Some(f), p) => f.eval(&p),
                        _ => crate::field::FAR,
                    },
                };
            }
        }
    }
    // Whether what is clear can be seen into: from the air in this node, or perhaps in the
    // next one if it goes on there. If not it gets no wall. Whoever digs it open changes
    // samples in here, so then this node is made anew.
    let shows = |clear: &[f64]| {
        let side = |x: usize| x == 0 || x == n;
        (0..val.len())
            .filter(|x| clear[*x] < 0.0 && val[*x] < 0.0)
            .any(|x| {
                let (i, j, k) = (x % n1, x / n1 % n1, x / (n1 * n1));
                side(i) || side(j) || side(k) || {
                    let around = |a: usize| a - 1..=a + 1;
                    around(k).any(|k| around(j).any(|j| around(i).any(|i| val[at(i, j, k)] >= 0.0)))
                }
            })
    };
    let clear = (ran || !pockets.is_empty()).then(|| {
        let mut clear = vec![crate::field::FAR; val.len()];
        for ([u, v, w], r) in &pockets {
            // the samples around it: distances this small are Euclidean, scaled by the height
            let far = 1.1 * (r + voxel);
            let reach = |mid: f64, wide: f64, from: f64| {
                let i = |x: f64| ((x - from) / h).clamp(0.0, n as f64);
                i(mid - wide).floor() as usize..=i(mid + wide).ceil() as usize
            };
            for k in reach(w.log2(), far / std::f64::consts::LN_2, t0) {
                let z = 2f64.powf(t0 + h * k as f64);
                for j in reach(*v, far * w, v0) {
                    let y = v0 + h * j as f64;
                    for i in reach(*u, far * w, u0) {
                        let x = u0 + h * i as f64;
                        let d2 = (x - u).powi(2) + (y - v).powi(2) + (z - w).powi(2);
                        let c = &mut clear[at(i, j, k)];
                        *c = c.min((d2 / (z * w)).sqrt() - r);
                    }
                }
            }
        }
        // most pockets are closed: only the others are worth a closer look
        if !ran && !shows(&clear) {
            return None;
        }
        for (k, j) in (0..n1).flat_map(|k| (0..n1).map(move |j| (k, j))) {
            for i in 0..n1 {
                let x = at(i, j, k);
                let (u, v, t) = (u0 + h * i as f64, v0 + h * j as f64, t0 + h * k as f64);
                let (c, u, v, t) = canonical(key.cell, u, v, t);
                // farther than a voxel is all the same
                clear[x] = match fields.get(&c) {
                    Some(f) if val[x] < 0.0 && (ran || clear[x] < voxel) => {
                        f.clear(&point(u, v, t)).clamp(-voxel, voxel)
                    }
                    _ => voxel,
                };
            }
        }
        shows(&clear).then_some(clear)
    });
    let clear = clear.flatten();
    let is_clear = |x: usize| clear.as_ref().is_some_and(|c| c[x] < 0.0);
    // the distance to all that isn't clear
    let wood = |x: usize| match &clear {
        Some(c) => val[x].max(-c[x]),
        None => val[x],
    };
    // which way is out of the ground, or if `wall`, out of what isn't clear
    let grad = |i: usize, j: usize, k: usize, wall: bool| -> [f64; 3] {
        let val = |x: usize| if wall { wood(x) } else { val[x] };
        let d = |a: usize, b: usize, step: f64| (val(a) - val(b)) / step;
        let gx = if i == 0 {
            d(at(1, j, k), at(0, j, k), h)
        } else if i == n {
            d(at(n, j, k), at(n - 1, j, k), h)
        } else {
            d(at(i + 1, j, k), at(i - 1, j, k), 2.0 * h)
        };
        let gy = if j == 0 {
            d(at(i, 1, k), at(i, 0, k), h)
        } else if j == n {
            d(at(i, n, k), at(i, n - 1, k), h)
        } else {
            d(at(i, j + 1, k), at(i, j - 1, k), 2.0 * h)
        };
        let gz = if k == 0 {
            d(at(i, j, 1), at(i, j, 0), h)
        } else if k == n {
            d(at(i, j, n), at(i, j, n - 1), h)
        } else {
            d(at(i, j, k + 1), at(i, j, k - 1), 2.0 * h)
        };
        [gx, gy, gz]
    };
    let table = case_table();
    let mut m = MeshData::default();
    // vertex per crossed grid edge, shared between cubes; plus which node faces it lies on
    let mut vmap: HashMap<(usize, usize), (i32, u8)> = HashMap::new();
    let corner = |c: usize, i: usize, j: usize, k: usize| {
        (i + (c & 1), j + ((c >> 1) & 1), k + ((c >> 2) & 1))
    };
    // Where the surface crosses the edge between two samples, and which faces of the node
    // that is on. An edge has at most one crossing: to the air, or if both ends are in the
    // ground, from what is clear to what isn't.
    type At = (usize, usize, usize);
    // where each vertex is, and where on its branch
    let mut places: Vec<(Cell, V4, Option<OnBark>)> = vec![];
    let mut add = |m: &mut MeshData, pa: At, pb: At| -> (i32, u8) {
        let (ia, ib) = (at(pa.0, pa.1, pa.2), at(pb.0, pb.1, pb.2));
        let (fa, fb) = (val[ia], val[ib]);
        let wall = fa < 0.0 && fb < 0.0;
        let t = match &clear {
            Some(c) if wall => c[ia] / (c[ia] - c[ib]),
            _ => fa / (fa - fb),
        };
        let t = t.clamp(0.0, 1.0);
        let lerp = |x: usize, y: usize| x as f64 + (y as f64 - x as f64) * t;
        let gi = (lerp(pa.0, pb.0), lerp(pa.1, pb.1), lerp(pa.2, pb.2));
        let (u, v, tt) = (u0 + h * gi.0, v0 + h * gi.1, t0 + h * gi.2);
        let ga = grad(pa.0, pa.1, pa.2, wall);
        let gb = grad(pb.0, pb.1, pb.2, wall);
        let g = std::array::from_fn(|x| ga[x] + (gb[x] - ga[x]) * t);
        let p = point(u, v, tt);
        let nrm = grad_to_normal(u, v, tt, g);
        // node faces this vertex lies on: both edge ends on the same boundary plane
        let mut mask = 0u8;
        let mut on = |x: usize, y: usize, lo: u8, hi: u8| {
            if x == 0 && y == 0 {
                mask |= lo;
            }
            if x == n && y == n {
                mask |= hi;
            }
        };
        on(pa.0, pb.0, 1, 2);
        on(pa.1, pb.1, 4, 8);
        on(pa.2, pb.2, 16, 32);
        let (c, cu, cv, ct) = canonical(key.cell, u, v, tt);
        let cp = point(cu, cv, ct);
        // beside what is clear is the wood that has its wall there
        let past = clear.is_some() && !is_clear(if fa < 0.0 { ia } else { ib });
        let look = |f: &CellField| f.look_past(&cp, voxel, wall || past);
        let look = fields.get(&c).map(look).unwrap_or_default();
        let ex = [
            0.0,
            0.0,
            if look.ridges {
                MAT_VOXEL_RIDGES
            } else {
                MAT_VOXEL
            },
        ];
        let vi = m.vert(&p, &nrm, look.color.unwrap_or(job.color), ex);
        m.inner.push([look.depth as f32, look.what as f32]);
        places.push((c, cp, look.on_bark));
        // light goes through what is clear: behind it is as light as at its surface
        let under = if wall { -(fa + (fb - fa) * t) } else { 0.0 };
        let open = openness(look.depth - under, job.cave);
        m.col[vi as usize][3] = open as f32;
        let shine = look.tree.and_then(|t| shine.get(&t));
        let light = shine.map(|s| s.in_the_open(&p, open));
        m.lit.push(light.map_or([0.0; 4], |l| shine::packed(&l)));
        (vi, mask)
    };
    let mut tris: Vec<[(i32, u8); 3]> = vec![];
    for k in 0..n {
        for j in 0..n {
            for i in 0..n {
                let mut case = 0usize;
                let mut seen = 0usize;
                for c in 0..8 {
                    let (a, b, cc) = corner(c, i, j, k);
                    if val[at(a, b, cc)] < 0.0 {
                        case |= 1 << c;
                        seen |= (is_clear(at(a, b, cc)) as usize) << c;
                    }
                }
                // what isn't clear, and the whole surface over what is
                let both = [(case & !seen, false), (case, true)];
                for (case, over) in both.into_iter().take(1 + (seen != 0) as usize) {
                    if case == 0 || case == 255 {
                        continue;
                    }
                    for poly in &table[case] {
                        let mut vs: Vec<(i32, u8)> = Vec::with_capacity(poly.len());
                        for &e in poly {
                            let (ca, cb) = EDGES[e];
                            let (a, b) = (corner(ca, i, j, k), corner(cb, i, j, k));
                            let (ia, ib) = (at(a.0, a.1, a.2), at(b.0, b.1, b.2));
                            let edge = (ia.min(ib), ia.max(ib));
                            vs.push(*vmap.entry(edge).or_insert_with(|| add(&mut m, a, b)));
                        }
                        for q in 1..vs.len() - 1 {
                            let t = [vs[0], vs[q], vs[q + 1]];
                            if over {
                                m.clear.extend(t.map(|v| v.0));
                            } else {
                                tris.push(t);
                            }
                        }
                    }
                }
            }
        }
    }
    lay_bark(&mut m, &mut tris, &places, &fields);
    for t in &tris {
        m.idx.extend_from_slice(&[t[0].0, t[1].0, t[2].0]);
    }
    // the mushrooms that stand in this chunk, where its voxels are no larger than they are
    let inside = |p: &V4| {
        let [u, v, w] = to_half(p);
        [(u, u0), (v, v0), (w.log2(), t0)]
            .iter()
            .all(|(x, x0)| (*x0..x0 + s).contains(x))
    };
    for (s, c) in shine
        .values()
        .flat_map(|s| s.glow.iter().map(move |c| (s, c)))
    {
        if c.r < 0.7 * voxel || locate(key.cell, &c.at).0 != key.cell || !inside(&c.at) {
            continue;
        }
        let first = m.pos.len();
        c.draw(&mut m);
        for i in first..m.pos.len() {
            let p = hnorm(&m.pos[i].map(|x| x as f64));
            m.inner.push([0.0; 2]);
            m.lit.push(shine::packed(&s.in_the_open(&p, 0.0)));
            m.col[i][3] = 0.0;
        }
    }
    // skirts: extrude boundary edges inward along -normal
    if job.skirt > 0.0 {
        let depth = job.skirt * h * key.radius() / (s * 0.75).max(1e-9);
        let mut skirt_of: HashMap<i32, i32> = HashMap::new();
        let mut down = |vi: i32, m: &mut MeshData| -> i32 {
            *skirt_of.entry(vi).or_insert_with(|| {
                let p = m.pos[vi as usize];
                let n = m.nor[vi as usize];
                let p = [p[0] as f64, p[1] as f64, p[2] as f64, p[3] as f64];
                let n = [n[0] as f64, n[1] as f64, n[2] as f64, n[3] as f64];
                let q = exp_map(&hnorm(&p), &snorm(&n), -depth);
                let c = m.col[vi as usize];
                let e = m.ex[vi as usize];
                let w = m.vert(&q, &n, [c[0], c[1], c[2]], [e[0], e[1], e[2]]);
                m.ex[w as usize] = e;
                m.col[w as usize][3] = c[3];
                m.inner.push(m.inner[vi as usize]);
                m.lit.push(m.lit[vi as usize]);
                w
            })
        };
        for t in &tris {
            for e in 0..3 {
                let (a, ma) = t[e];
                let (b, mb) = t[(e + 1) % 3];
                if ma & mb != 0 {
                    let a2 = down(a, &mut m);
                    let b2 = down(b, &mut m);
                    m.idx.extend_from_slice(&[a, b, b2, a, b2, a2]);
                }
            }
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edits::{EditMode, EditOp};
    use crate::field::CellField;

    fn ball_fields(cell: Cell, center: V4, r: f64) -> Arc<HashMap<Cell, Arc<CellField>>> {
        // a "fill" op in empty space makes a ball; every owner cell bakes it
        let op = EditOp::ball(cell, center, r, EditMode::Fill);
        let map = owner_cells(cell)
            .into_iter()
            .map(|c| (c, Arc::new(CellField::baked(c, vec![], &[op], 0, 0.05))))
            .collect();
        Arc::new(map)
    }

    /// The default world around the start, as the streamer indexes it.
    fn default_world() -> (
        crate::field::FieldIndex,
        HashMap<Cell, Arc<crate::solid::Solid>>,
    ) {
        world_of(&crate::params::WorldParams::default())
    }
    fn world_of(
        params: &crate::params::WorldParams,
    ) -> (
        crate::field::FieldIndex,
        HashMap<Cell, Arc<crate::solid::Solid>>,
    ) {
        let mut index = crate::field::FieldIndex::new();
        index.set_world(params);
        let mut solids = HashMap::new();
        let home = crate::solid::spawn_slot();
        for (a, b) in [(0, 0), (1, 0), (0, 1), (-1, 0), (0, -1), (1, 1)] {
            let t = Arc::new(crate::tree::generate(params, home.offset(a, b)));
            index.add_solid(&t);
            solids.insert(t.slot, t);
        }
        (index, solids)
    }

    /// A chunk that is skipped would have been empty, and the field inside a chunk
    /// stays within the bounds that decide it. Bark, blending, tapers and chunks on
    /// cell borders included.
    #[test]
    fn a_skipped_chunk_has_no_surface() {
        let (mut index, solids) = default_world();
        let mut rng = h3_space::rng::Rng::new(3);
        let mut cells: Vec<Cell> = solids
            .values()
            .flat_map(|t| t.caps.iter().step_by(9).map(|c| locate(t.slot, &c.a).0))
            .collect();
        cells.sort_by_key(|c| (c.k, c.i, c.j));
        cells.dedup();
        let (mut skipped, mut kept) = (0, 0);
        for n in 0..9000 {
            let cell = cells[(rng.next() * cells.len() as f64) as usize];
            let mut key = NodeKey::root(cell);
            // down to a random size, staying close to the surface
            let depth = (n % 6) + 1;
            let fields: HashMap<Cell, Arc<CellField>> = owner_cells(cell)
                .into_iter()
                .map(|c| (c, index.cell_field(&solids, c)))
                .collect();
            let f = fields[&cell].clone();
            for _ in 0..depth {
                let kids = key.children();
                let close = kids
                    .iter()
                    .min_by(|a, b| {
                        let d = |k: &NodeKey| f.eval_base(&k.center()).abs();
                        d(a).total_cmp(&d(b))
                    })
                    .unwrap();
                key = if rng.next() < 0.75 {
                    *close
                } else {
                    kids[(rng.next() * 8.0) as usize]
                };
            }
            let (lo, hi) = f.bounds(&key.center(), key.radius() + 0.002);
            let (u, v, t, s) = key.extent();
            for _ in 0..8 {
                let p = point(u + s * rng.next(), v + s * rng.next(), t + s * rng.next());
                let x = f.eval_base(&p);
                assert!(lo <= x && x <= hi, "{x} outside {lo}..{hi} in {key:?}");
                // at one point nothing but bark and blending is left
                let (lo, hi) = f.bounds(&p, 0.0);
                assert!(lo <= x + 1e-12 && x <= hi + 1e-12, "{x} outside {lo}..{hi}");
            }
            if node_may_have_surface(&fields, &key, false) {
                kept += 1;
                continue;
            }
            skipped += 1;
            let m = mesh_node(&NodeJob {
                key,
                fields: Arc::new(fields),
                n: 16,
                skirt: 2.0,
                color: [1.0; 3],
                cave: (0.0, 0.0),
                see_through: false,
            });
            assert_eq!(m.tris(), 0, "skipped a surface in {key:?}");
        }
        assert!(
            kept > 1000 && skipped > 1000,
            "{kept} kept, {skipped} skipped"
        );
    }

    /// Samples far from any surface are taken together. The chunks are the same as if each
    /// had been asked for, resin and all, and most samples are saved.
    #[test]
    fn far_samples_are_not_missed() {
        let (mut index, solids) = default_world();
        let mut rng = h3_space::rng::Rng::new(5);
        let caps: Vec<_> = solids
            .values()
            .flat_map(|t| t.caps.iter().map(|c| (t.slot, *c)))
            .filter(|(_, c)| c.r0 > 0.003)
            .collect();
        let (mut some, mut clear) = (0, 0);
        for n in 0..500u32 {
            let (slot, c) = caps[(rng.next() * caps.len() as f64) as usize];
            let (cell, m) = locate(slot, &exp_map(&c.a, &c.n0, c.r0));
            let p = to_half(&m.apply(&exp_map(&c.a, &c.n0, c.r0)));
            let mut key = NodeKey::root(cell);
            while u32::from(key.level) < 1 + n % 6 {
                let kids = key.children();
                key = *(kids.iter().min_by(|a, b| a.dist(p).total_cmp(&b.dist(p)))).unwrap();
            }
            let fields = owner_cells(cell).into_iter();
            let fields = fields.map(|c| (c, index.cell_field(&solids, c)));
            let job = NodeJob {
                key,
                fields: Arc::new(fields.collect()),
                n: CHUNK_N,
                skirt: 2.0,
                color: [1.0; 3],
                cave: (0.01, 0.02),
                see_through: true,
            };
            let a = mesh_sampled(&job, None, false);
            let b = mesh_sampled(&job, None, true);
            some += (a.tris() > 0) as usize;
            clear += !a.clear.is_empty() as usize;
            assert_eq!(a.inner.len(), a.pos.len(), "{key:?}");
            assert_eq!((a.ex, a.inner), (b.ex, b.inner), "{key:?}");
            assert_eq!((a.pos, a.nor, a.col), (b.pos, b.nor, b.col), "{key:?}");
            assert_eq!((a.idx, a.clear, a.lit), (b.idx, b.clear, b.lit), "{key:?}");
        }
        assert!(
            some > 300 && clear > 5,
            "{some} with a surface, {clear} with resin"
        );
    }

    /// What is kept of the ground between two scoops makes no difference to a chunk, and it
    /// is asked for anew when a tree arrives, not when somebody digs.
    #[test]
    fn a_chunk_is_the_same_with_what_was_kept() {
        let (mut index, solids) = default_world();
        let tree = &solids[&crate::solid::spawn_slot()];
        let cap = tree.caps.iter().max_by(|a, b| a.r0.total_cmp(&b.r0));
        let cap = cap.unwrap();
        let level = index.bake_level() - 5;
        let undug = Undug::new();
        let mut before = None;
        for scoop in 0..4 {
            let along = exp_map(&cap.a, &cap.n0, cap.r0 - 0.0005 * scoop as f64);
            let (cell, m) = locate(tree.slot, &along);
            let p = m.apply(&along);
            let was = index.changes(owner_cells(cell));
            index.push_edit(&solids, EditOp::ball(cell, p, 0.002, EditMode::Dig));
            assert_eq!(index.changes(owner_cells(cell)), was);
            let mut key = NodeKey::root(cell);
            while key.level < level {
                let kids = key.children();
                let near = |k: &&NodeKey| k.dist(to_half(&p));
                key = *kids
                    .iter()
                    .min_by(|a, b| near(a).total_cmp(&near(b)))
                    .unwrap();
            }
            let fields = owner_cells(cell).into_iter();
            let fields = fields.map(|c| (c, index.cell_field(&solids, c)));
            let job = NodeJob {
                key: *before.get_or_insert(key),
                fields: Arc::new(fields.collect()),
                n: CHUNK_N,
                skirt: 2.0,
                color: [1.0; 3],
                cave: (0.01, 0.02),
                see_through: true,
            };
            let a = mesh_sampled(&job, None, false);
            let b = mesh_dug(&job, Some(&undug));
            assert!(a.tris() > 100 && undug.get().is_some());
            assert_eq!((a.pos, a.nor, a.col), (b.pos, b.nor, b.col));
            assert_eq!((a.idx, a.clear, a.lit), (b.idx, b.clear, b.lit));
        }
        let cell = locate(tree.slot, &cap.a).0;
        let was = index.changes([cell]);
        index.remove_solid(tree);
        assert!(index.changes([cell]) > was);
    }

    /// Where nobody dug the surface is bark, however coarse its voxels are, or resin
    /// where they are fine enough for it.
    #[test]
    fn undug_ground_shows_no_wood() {
        let params = crate::params::WorldParams::default();
        let (seen, resin) = colors_of(&params, 0..7, 560);
        assert!(seen.iter().all(|&n| n > 1000), "{seen:?}");
        assert!(resin[5] > 0 && resin[6] > 0, "{resin:?}");
        assert_eq!(resin[..5], [0; 5], "too coarse for it");
    }

    /// In a small world, and on a branch a metre thick, bark is thinner than a voxel.
    #[test]
    fn thin_bark_shows_no_wood() {
        let params = crate::params::WorldParams::default();
        for r_meters in [20.0, 50.0] {
            let small = crate::params::WorldParams {
                r_meters,
                ..params.clone()
            };
            colors_of(&small, 0..2, 60);
        }
        let thin = crate::params::WorldParams {
            test: crate::testworld::TestWorld::Cylinder,
            test_radius: 1.0 / params.r_meters,
            ..params
        };
        colors_of(&thin, 5..7, 60);
    }

    /// Colors chunks of the sizes `levels` around `count` random places on the bark, none
    /// of which may be wood. How many vertices of each size there were, and of resin.
    fn colors_of(
        params: &crate::params::WorldParams,
        levels: std::ops::Range<u32>,
        count: u32,
    ) -> ([usize; 7], [usize; 7]) {
        use crate::materials::{ALL, HEARTWOOD, RESIN, WOOD};
        let (_, mut solids) = world_of(params);
        // a hole that grew is meant to show wood
        let mut index = crate::field::FieldIndex::new();
        index.set_world(params);
        for t in solids.values_mut() {
            let t = Arc::make_mut(t);
            t.features.clear();
            t.by_cell = Default::default();
            index.add_solid(t);
        }
        let mut caps: Vec<(Cell, crate::solid::Capsule)> = solids
            .values()
            .flat_map(|t| t.caps.iter().map(|c| (t.slot, *c)))
            .collect();
        caps.sort_by_key(|(s, c)| (*s, c.chain, c.s0.to_bits()));
        let mut rng = crate::rng::Rng::new(5);
        let mut seen = [0; 7];
        let mut resin = [0; 7];
        for n in 0..count {
            // the chunk of some size that holds a random place on the bark
            let (slot, c) = caps[(rng.next() * caps.len() as f64) as usize];
            let a = rng.next() * std::f64::consts::TAU;
            let out = add(&scale(&c.n0, a.cos()), &scale(&c.m0, a.sin()));
            let (cell, to) = locate(slot, &exp_map(&c.a, &out, c.r0));
            let [u, v, w] = to_half(&to.apply(&exp_map(&c.a, &out, c.r0)));
            let level = (levels.start + n % levels.len() as u32) as u8;
            let at = |x: f64| ((x * (1 << level) as f64) as u32).min((1 << level) - 1);
            let key = NodeKey {
                cell,
                level,
                x: at(u),
                y: at(v),
                z: at(w.log2()),
            };
            let fields: HashMap<Cell, Arc<CellField>> = owner_cells(cell)
                .into_iter()
                .map(|c| (c, index.cell_field(&solids, c)))
                .collect();
            let m = mesh_node(&NodeJob {
                key,
                fields: Arc::new(fields),
                n: CHUNK_N,
                skirt: 0.0,
                color: [1.0; 3],
                cave: (0.0, 0.0),
                see_through: false,
            });
            for c in &m.col {
                let is = |id: usize| ALL[id].color == [c[0], c[1], c[2]];
                assert!(!is(WOOD) && !is(HEARTWOOD), "wood on {key:?}");
                seen[key.level as usize] += 1;
                resin[key.level as usize] += is(RESIN) as usize;
            }
            // the light is that of the tree it is on, the same as its tubes have
            assert_eq!(m.lit.len(), m.pos.len());
            let near = &index.cell_field(&solids, cell).shine;
            for (p, lit) in m.pos.iter().zip(&m.lit).step_by(41) {
                let p = p.map(|x| x as f64);
                let own = solids.iter().any(|(slot, t)| {
                    let map = chart_map(*slot, cell);
                    let (v, all) = t.shine.at(&map.linv().apply(&p));
                    let want = shine::packed(&(map.apply(&v), all));
                    let off = |(a, b): (&f32, &f32)| (a - b).abs() < 2e-3 * (1.0 + a.abs());
                    want.iter().zip(lit).all(off)
                });
                assert!(own, "{lit:?} in {key:?} is no tree's of {}", near.len());
            }
        }
        (seen, resin)
    }

    #[test]
    fn case_table_closes_every_polygon() {
        let t = case_table();
        assert_eq!(t.len(), 256);
        assert!(t[0].is_empty() && t[255].is_empty());
        for (case, polys) in t.iter().enumerate() {
            let crossed = EDGES
                .iter()
                .filter(|&&(a, b)| ((case >> a) & 1) != ((case >> b) & 1))
                .count();
            let used: usize = polys.iter().map(|p| p.len()).sum();
            assert_eq!(used, crossed, "case {case}");
            assert!(polys.iter().all(|p| p.len() >= 3));
        }
    }

    #[test]
    fn closed_surface_is_watertight() {
        let cell = Cell::new(0, 0, 0);
        let key = NodeKey::root(cell);
        let fields = ball_fields(cell, point(0.5, 0.5, 0.5), 0.15);
        let m = mesh_node(&NodeJob {
            n: N,
            key,
            fields,
            skirt: 0.0,
            color: [1.0; 3],
            cave: (0.0, 0.0),
            see_through: false,
        });
        assert!(m.tris() > 100);
        let mut edges: HashMap<(i32, i32), u32> = HashMap::new();
        for t in m.idx.chunks(3) {
            for e in 0..3 {
                let (a, b) = (t[e], t[(e + 1) % 3]);
                *edges.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
        assert!(
            edges.values().all(|&n| n == 2),
            "open or non-manifold edges found"
        );
        // vertices lie on the sphere
        let c = point(0.5, 0.5, 0.5);
        for p in &m.pos {
            let q = [p[0] as f64, p[1] as f64, p[2] as f64, p[3] as f64];
            assert!((hdist(&hnorm(&q), &c) - 0.15).abs() < 0.01);
        }
    }

    #[test]
    fn neighbors_share_boundary_vertices_exactly() {
        // a ball across the face between cell a and its +x neighbor
        let a = Cell::new(4, 4, 0);
        let b = a.offset(1, 0);
        let center = point(1.0, 0.5, 0.5);
        let op = EditOp::ball(a, center, 0.1, EditMode::Fill);
        let map: HashMap<Cell, Arc<CellField>> = owner_cells(a)
            .into_iter()
            .chain(owner_cells(b))
            .map(|c| (c, Arc::new(CellField::baked(c, vec![], &[op], 0, 0.05))))
            .collect();
        let fields = Arc::new(map);
        let ma = mesh_node(&NodeJob {
            n: N,
            key: NodeKey::root(a),
            fields: fields.clone(),
            skirt: 0.0,
            color: [1.0; 3],
            cave: (0.0, 0.0),
            see_through: false,
        });
        let mb = mesh_node(&NodeJob {
            n: N,
            key: NodeKey::root(b),
            fields,
            skirt: 0.0,
            color: [1.0; 3],
            cave: (0.0, 0.0),
            see_through: false,
        });
        let to_a = chart_map(b, a);
        let on_face = |p: &[f32; 4]| {
            (to_half(&[p[0] as f64, p[1] as f64, p[2] as f64, p[3] as f64])[0] - 1.0).abs() < 1e-6
        };
        let va: Vec<V4> = ma
            .pos
            .iter()
            .filter(|p| on_face(p))
            .map(|p| [p[0] as f64, p[1] as f64, p[2] as f64, p[3] as f64])
            .collect();
        let vb: Vec<V4> = mb
            .pos
            .iter()
            .map(|p| to_a.apply(&[p[0] as f64, p[1] as f64, p[2] as f64, p[3] as f64]))
            .collect();
        assert!(va.len() > 5);
        for p in &va {
            let best = vb
                .iter()
                .map(|q| hdist(&hnorm(p), &hnorm(q)))
                .fold(f64::MAX, f64::min);
            assert!(best < 1e-5, "unmatched boundary vertex, off by {best}");
        }
    }

    /// The chunk of size `level` that `p`, a point of `cell`'s chart, is in.
    fn chunk_at(cell: Cell, p: &V4, level: u8) -> NodeKey {
        let (cell, to) = locate(cell, p);
        let [u, v, w] = to_half(&to.apply(p));
        let at = |x: f64| ((x * (1 << level) as f64) as u32).min((1 << level) - 1);
        NodeKey {
            cell,
            level,
            x: at(u),
            y: at(v),
            z: at(w.log2()),
        }
    }

    /// The bark on a triangle is as large as the triangle: none is drawn all the way round
    /// the branch, or from one branch to another.
    #[test]
    fn bark_is_not_smeared() {
        let params = crate::params::WorldParams::default();
        let (mut index, solids) = default_world();
        let level = crate::terrain::Terrain::finest_level(params.r_meters, 1.0, 0.0);
        let mut dice = crate::rng::Rng::new(6);
        let mut caps: Vec<_> = (solids.values())
            .flat_map(|t| t.caps.iter().map(|c| (t.slot, *c)))
            .collect();
        caps.sort_by_key(|(s, c)| (*s, c.chain, c.s0.to_bits()));
        let (mut all, mut smeared, mut second) = (0, 0, 0);
        for i in 0..240 {
            let (slot, c) = caps[(dice.next() * caps.len() as f64) as usize];
            // often where its turns begin again
            let a = std::f64::consts::PI * if i % 2 == 0 { 1.0 } else { 2.0 * dice.next() };
            let out = add(&scale(&c.n0, a.cos()), &scale(&c.m0, a.sin()));
            let key = chunk_at(slot, &exp_map(&c.a, &out, c.r0), level - (i % 3) as u8);
            let fields: HashMap<Cell, Arc<CellField>> = owner_cells(key.cell)
                .into_iter()
                .map(|c| (c, index.cell_field(&solids, c)))
                .collect();
            let m = mesh_node(&NodeJob {
                key,
                fields: Arc::new(fields),
                n: CHUNK_N,
                skirt: 0.0,
                color: [1.0; 3],
                cave: (0.0, 0.0),
                see_through: false,
            });
            let at = |i: i32| hnorm(&m.pos[i as usize].map(|x| x as f64));
            let ex = |i: i32| m.ex[i as usize].map(|x| x as f64);
            second += m.ex.iter().filter(|e| e[1].abs() > 0.5).count();
            for t in m.idx.chunks(3) {
                if t.iter().all(|i| ex(*i)[2] as f32 != MAT_VOXEL_RIDGES) {
                    continue;
                }
                all += 1;
                smeared += (0..3).any(|k| {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    let (x, y) = (ex(a), ex(b));
                    let r = x[3].min(y[3]);
                    let run = (x[4] - y[4]) * r;
                    let around = (x[1] - y[1]) * std::f64::consts::TAU * r;
                    run.hypot(around) > 1.5 * hdist(&at(a), &at(b)) + 1e-4
                }) as usize;
            }
        }
        assert!(
            all > 20_000 && second > 100,
            "{all} triangles, {second} second vertices"
        );
        let share = smeared as f64 / all as f64;
        assert!(share < 0.002, "{smeared} of {all}");
        println!("{smeared} of {all}, {second} second vertices");
    }

    /// Looks through resin from many sides, through all chunks around it, those left out as
    /// having no surface included: there is an opaque wall before the wood behind it. And
    /// apart from the walls the ground has the triangles it has without looking through it.
    #[test]
    fn wood_is_behind_all_resin() {
        use crate::params::WorldParams;
        // at the second scale pockets lie across the walls of chunks
        for (r_meters, dug) in [(2000.0, false), (1330.0, false), (1330.0, true)] {
            let params = WorldParams {
                r_meters,
                ..WorldParams::default()
            };
            let (mut index, solids) = world_of(&params);
            let level = crate::terrain::Terrain::finest_level(r_meters, 1.0, 0.0);
            let mut dice = crate::rng::Rng::new(8);
            let grown = solids.iter().filter(|(_, t)| !t.caps.is_empty());
            let mut slots: Vec<Cell> = grown.map(|(slot, _)| *slot).collect();
            slots.sort_by_key(|c| (c.k, c.i, c.j));
            let (mut places, mut through, mut walls_only) = (0, 0, 0);
            for _ in 0..200_000 {
                if places == 14 {
                    break;
                }
                // a place in resin, not far below the bark, or in a drip on it
                let t = &solids[&slots[(dice.next() * slots.len() as f64) as usize]];
                let drips: Vec<_> = (t.features.iter())
                    .filter(|f| f.stuff == crate::features::Stuff::Resin)
                    .collect();
                let (slot, at) = if places % 3 == 0 && !drips.is_empty() {
                    let f = drips[(dice.next() * drips.len() as f64) as usize];
                    (t.slot, f.at)
                } else {
                    let c = &t.caps[(dice.next() * t.caps.len() as f64) as usize];
                    let a = dice.next() * std::f64::consts::TAU;
                    let out = add(&scale(&c.n0, a.cos()), &scale(&c.m0, a.sin()));
                    let deep = 6.0 * dice.next() / r_meters;
                    (t.slot, exp_map(&c.a, &out, c.r0 - deep))
                };
                let (cell, to) = locate(slot, &at);
                let at = to.apply(&at);
                let f = index.cell_field(&solids, cell);
                if f.clear(&at) >= 0.0 || f.eval(&at).abs() > 6.0 / r_meters {
                    continue;
                }
                places += 1;
                if dug {
                    let op = EditOp::ball(cell, at, 2.5 / r_meters, EditMode::Dig);
                    index.push_edit(&solids, op);
                }
                // everything in a chart of its own, where numbers are small
                let [u, v, w] = to_half(&at);
                let home = sim_mat(w, u, v).linv();
                let r = 9.0 / r_meters;
                let voxel = 0.7 / ((1u32 << level) as f64 * CHUNK_N as f64);
                let mut keys = std::collections::HashSet::new();
                for x in -4..=4 {
                    for y in -4..=4 {
                        for z in -4..=4 {
                            let v = [x, y, z].map(|a| a as f64 * r / 4.0);
                            let far = v.iter().map(|x| x * x).sum::<f64>().sqrt();
                            if far > 1.8 * r {
                                continue;
                            }
                            let p = home.linv().apply(&hnorm(&[v[0], v[1], v[2], 1.0]));
                            keys.insert(chunk_at(cell, &p, level));
                        }
                    }
                }
                let klein = |p: &V4| [p[0] / p[3], p[1] / p[3], p[2] / p[3]];
                let mut opaque: Vec<[[f64; 3]; 3]> = vec![];
                for key in keys {
                    let fields: HashMap<Cell, Arc<CellField>> = owner_cells(key.cell)
                        .into_iter()
                        .map(|c| (c, index.cell_field(&solids, c)))
                        .collect();
                    let plain = node_may_have_surface(&fields, &key, false);
                    if !plain && !node_may_have_surface(&fields, &key, true) {
                        continue;
                    }
                    let job = NodeJob {
                        key,
                        fields: Arc::new(fields),
                        n: CHUNK_N,
                        skirt: 0.0,
                        color: [1.0; 3],
                        cave: (0.0, 0.0),
                        see_through: true,
                    };
                    let m = mesh_node(&job);
                    walls_only += (!plain && !m.idx.is_empty()) as usize;
                    assert_eq!(m.lit.len(), m.pos.len());
                    let shape = |m: &MeshData, idx: &[i32]| -> Vec<[[u32; 4]; 3]> {
                        let p = |i: i32| m.pos[i as usize].map(f32::to_bits);
                        idx.chunks(3).map(|t| [p(t[0]), p(t[1]), p(t[2])]).collect()
                    };
                    let both: std::collections::HashSet<_> = (shape(&m, &m.idx).into_iter())
                        .chain(shape(&m, &m.clear))
                        .collect();
                    let off = mesh_node(&NodeJob {
                        see_through: false,
                        ..job
                    });
                    assert!(off.clear.is_empty());
                    assert!(shape(&off, &off.idx).iter().all(|t| both.contains(t)));
                    let to = home.mul(&chart_map(key.cell, cell));
                    let p = |i: i32| klein(&to.apply(&hnorm(&m.pos[i as usize].map(|x| x as f64))));
                    opaque.extend(m.idx.chunks(3).map(|t| [p(t[0]), p(t[1]), p(t[2])]));
                }
                for _ in 0..150 {
                    // from somewhere around to somewhere near the middle
                    let mut some = |far: f64| loop {
                        let v = [0; 3].map(|_| 2.0 * dice.next() - 1.0);
                        let l = v.iter().map(|x| x * x).sum::<f64>().sqrt();
                        if l < 1.0 && l > 0.1 {
                            break v.map(|x| x * far);
                        }
                    };
                    let (from, near) = (some(r), some(0.3 * r));
                    let way: [f64; 3] = std::array::from_fn(|x| near[x] - from[x]);
                    let long = way.iter().map(|x| x * x).sum::<f64>().sqrt();
                    let way = way.map(|x| x / long);
                    let spot = |s: f64| {
                        let p: [f64; 3] = std::array::from_fn(|x| from[x] + way[x] * s);
                        let p = home.linv().apply(&hnorm(&[p[0], p[1], p[2], 1.0]));
                        let (c, to) = locate(cell, &p);
                        (c, to.apply(&p))
                    };
                    // the first wood on its way that is not only just wood
                    let mut resin = false;
                    let mut wood = None;
                    for i in 0..(1.5 * r / (0.5 * voxel)) as usize {
                        let s = i as f64 * 0.5 * voxel;
                        let (c, p) = spot(s);
                        let f = index.cell_field(&solids, c);
                        let (ground, clear) = (f.eval(&p), f.clear(&p));
                        if i == 0 && ground < voxel {
                            break; // starts in the ground
                        }
                        resin |= ground < 0.0 && clear < 0.0;
                        if ground.max(-clear) < -1.5 * voxel {
                            wood = Some(s);
                            break;
                        }
                    }
                    let Some(wood) = wood.filter(|_| resin) else {
                        continue;
                    };
                    let inside = (0..3).map(|x| from[x] + way[x] * wood);
                    if inside.map(|x| x * x).sum::<f64>().sqrt() > r {
                        continue;
                    }
                    through += 1;
                    let hit = opaque.iter().any(|t| hits(&from, &way, t, wood));
                    assert!(hit, "nothing opaque at {r_meters}, dug: {dug}, {at:?}");
                }
            }
            assert!(
                places == 14 && through > 100,
                "{places} places, {through} rays"
            );
            println!("{r_meters}, dug {dug}: {through} rays, {walls_only} chunks of walls only");
        }
    }

    /// A chunk that is all ground is still made if resin reaches into it from the next one:
    /// it has a part of the wall.
    #[test]
    fn walls_behind_resin_are_not_left_out() {
        let params = crate::params::WorldParams {
            // here pockets lie across the walls of chunks
            r_meters: 1330.0,
            ..Default::default()
        };
        let (mut index, solids) = world_of(&params);
        let level = crate::terrain::Terrain::finest_level(params.r_meters, 1.0, 0.0);
        let mut dice = crate::rng::Rng::new(4);
        let mut caps: Vec<_> = (solids.values())
            .flat_map(|t| t.caps.iter().map(|c| (t.slot, *c)))
            .collect();
        caps.sort_by_key(|(s, c)| (*s, c.chain, c.s0.to_bits()));
        let (mut walls, mut left_out, mut seen) = (0, 0, std::collections::HashSet::new());
        for _ in 0..5_000 {
            let (slot, c) = caps[(dice.next() * caps.len() as f64) as usize];
            let a = dice.next() * std::f64::consts::TAU;
            let out = add(&scale(&c.n0, a.cos()), &scale(&c.m0, a.sin()));
            let deep = (8.0 + 20.0 * dice.next()) / params.r_meters;
            let key = chunk_at(slot, &exp_map(&c.a, &out, c.r0 - deep), level);
            if !seen.insert(key) {
                continue;
            }
            let fields: HashMap<Cell, Arc<CellField>> = owner_cells(key.cell)
                .into_iter()
                .map(|c| (c, index.cell_field(&solids, c)))
                .collect();
            let (u, v, w, s) = key.extent();
            let f = &fields[&key.cell];
            if node_may_have_surface(&fields, &key, false)
                || f.eval(&key.center()) > 0.0
                || (f
                    .makeup
                    .pockets(key.cell, [u, v, w], [u + s, v + s, w + s], f.most_resin()))
                .is_empty()
            {
                continue;
            }
            let made = node_may_have_surface(&fields, &key, true);
            let m = mesh_node(&NodeJob {
                key,
                fields: Arc::new(fields),
                n: CHUNK_N,
                skirt: 0.0,
                color: [1.0; 3],
                cave: (0.0, 0.0),
                see_through: true,
            });
            assert!(m.clear.is_empty(), "no air in there");
            let on_a_face = m.pos.iter().any(|p| {
                let [x, y, z] = to_half(&hnorm(&p.map(|x| x as f64)));
                let at = [(x - u) / s, (y - v) / s, (z.log2() - w) / s];
                at.iter().any(|x| x.min(1.0 - x) < 1e-3)
            });
            assert!(made || !on_a_face, "the wall in {key:?} is left out");
            walls += on_a_face as usize;
            left_out += !made as usize;
        }
        assert!(
            walls > 20 && left_out > 20,
            "{walls} walls, {left_out} left out"
        );
    }

    /// Whether the ray meets the triangle before it is `most` away.
    fn hits(from: &[f64; 3], way: &[f64; 3], t: &[[f64; 3]; 3], most: f64) -> bool {
        let sub = |a: &[f64; 3], b: &[f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let cross = |a: &[f64; 3], b: &[f64; 3]| {
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        let dot = |a: &[f64; 3], b: &[f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let (e, f) = (sub(&t[1], &t[0]), sub(&t[2], &t[0]));
        let h = cross(way, &f);
        let det = dot(&e, &h);
        if det == 0.0 {
            return false;
        }
        let s = sub(from, &t[0]);
        let q = cross(&s, &e);
        let (a, b) = (dot(&s, &h) / det, dot(way, &q) / det);
        // what lies right on an edge counts for both sides of it
        let edge = -1e-3;
        a >= edge && b >= edge && a + b <= 1.0 - edge && (0.0..most).contains(&(dot(&f, &q) / det))
    }

    #[test]
    fn canonical_moves_upper_faces_to_owners() {
        let c = Cell::new(3, 6, 2);
        assert_eq!(canonical(c, 1.0, 0.5, 0.5).0, c.offset(1, 0));
        let (o, u, v, t) = canonical(c, 0.5, 0.25, 1.0);
        assert_eq!(o, c.parent());
        assert_eq!((u, v, t), ((0.5 + 1.0) * 0.5, 0.25 * 0.5, 0.0));
        let (o, _, _, _) = canonical(c, 0.25, 0.5, 0.0);
        assert_eq!(o, c);
    }
}

#[cfg(test)]
mod cave_tests {
    use super::*;
    use crate::edits::{EditMode, EditOp};
    use crate::field::CellField;
    use crate::solid::Capsule;

    #[test]
    fn dug_tunnels_are_dark_and_the_outside_is_open() {
        // a thick horizontal chain through the cell, with a tunnel dug down into it
        let r_m = 1000.0;
        let cell = Cell::new(0, 0, 0);
        let a = point(-0.5, 0.5, 0.4);
        let b = point(1.5, 0.5, 0.4);
        let mut cap = Capsule::new(a, b, 0.12, 0.12, [0.0, 1.0, 0.0, 0.0], 0.0, 0.12);
        cap.chain = 1;
        let mid = hnorm(&add(&a, &b)); // on the axis (a geodesic arcs up between a and b)
        let top = exp_map(&mid, &toward(&mid, &crate::lorentz::LIGHT), 0.12);
        let mut ops = vec![];
        for k in 0..12 {
            // a shaft from the surface toward the axis, 8 m wide, 60 m deep
            let c = exp_map(&top, &toward(&top, &mid), k as f64 * 5.0 / r_m);
            ops.push(EditOp::ball(cell, c, 4.0 / r_m, EditMode::Dig));
        }
        let mut map = HashMap::new();
        for c in owner_cells(cell) {
            let m = chart_map(cell, c);
            let mut cc = cap;
            cc = cc.transformed(&m);
            // the node is at level 3 with N = 16 samples: a level 2 grid (128) matches
            map.insert(
                c,
                Arc::new(CellField::baked(c, vec![cc], &ops, 2, 4.0 / r_m)),
            );
        }
        let key = NodeKey {
            cell,
            level: 3,
            x: 4,
            y: 4,
            z: 0,
        };
        // pick the node containing the middle of the shaft
        let ph = to_half(&exp_map(&top, &toward(&top, &mid), 30.0 / r_m));
        let key = NodeKey {
            x: (ph[0] * 8.0) as u32,
            y: (ph[1] * 8.0) as u32,
            z: (ph[2].log2() * 8.0) as u32,
            ..key
        };
        let m = mesh_node(&NodeJob {
            n: N,
            key,
            fields: Arc::new(map),
            skirt: 0.0,
            color: [1.0; 3],
            cave: (2.0 / r_m, 14.0 / r_m),
            see_through: false,
        });
        assert!(m.tris() > 50, "no surface meshed");
        let mut deep_dark = 0;
        let mut deep = 0;
        let mut outside_open = 0;
        let mut outside = 0;
        for (p, c) in m.pos.iter().zip(&m.col) {
            let q = hnorm(&[p[0] as f64, p[1] as f64, p[2] as f64, p[3] as f64]);
            let depth = -cap.sdf(&q) * r_m;
            if depth > 20.0 {
                deep += 1;
                if c[3] < 0.2 {
                    deep_dark += 1;
                }
            } else if depth < 0.5 {
                outside += 1;
                if c[3] > 0.9 {
                    outside_open += 1;
                }
            }
        }
        assert!(deep > 0 && outside > 0, "deep {deep}, outside {outside}");
        assert_eq!(deep_dark, deep, "every deep tunnel vertex is dark");
        assert_eq!(
            outside_open, outside,
            "the outer surface is open to the sky"
        );
    }
}
