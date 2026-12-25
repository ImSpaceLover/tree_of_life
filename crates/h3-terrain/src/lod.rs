//! Level of detail for branches and leaves: meshes only as fine as they can be seen.
//!
//! Everything follows from one angle, `WorldParams::detail`. At distance d (R) a length x
//! covers the angle x / sinh d, so a branch or leaf thinner than `detail · sinh d` is
//! left out, and the sides and bends of the rest are as few as keep the shape within that
//! of the real one. sinh d grows like e^d: every R further away needs a third of the
//! triangles, and there is seven times as much to see.

use crate::lorentz::*;
use crate::mesh::*;
use crate::params::WorldParams;
use crate::solid::{make_chain, Ball, Chain, Piece, Solid};
use crate::tiling::*;
use crate::tree::grow;
use h3_space::cull::Ball as Around;

/// Numbers of sides a coarse tube can have. Few steps, so one rarely changes along a limb.
const SIDES: [usize; 7] = [4, 6, 8, 12, 16, 24, 36];
/// At most this many turtle steps become one straight stretch of tube.
const LONGEST: usize = 12;
/// How much farther from round than its tolerance a shape's sides may be: a tube is
/// widened to its average thickness, which halves the error, and a leaf is a lump anyway.
const TUBE_ROUND: f64 = 2.0;
const LEAF_ROUND: f64 = 4.0;
/// Sides of the most detailed leaf here. Those next to you have more (`mesh_piece`).
const LEAF_SIDES: usize = 14;

/// How many sides keep a circle of radius `r` within `tol` of round.
fn sides_for(r: f64, tol: f64) -> usize {
    let n = std::f64::consts::PI / (1.0 - tol / r).clamp(0.0, 1.0).acos().max(1e-3);
    *SIDES.iter().find(|s| **s as f64 >= n).unwrap_or(&36)
}

/// How far `p` is from the geodesic through `a` with unit tangent `t`.
fn off_line(p: &V4, a: &V4, t: &V4) -> f64 {
    let q = lin(p, 1.0, a, mdot(p, a));
    let q = lin(&q, 1.0, t, -mdot(p, t));
    mdot(&q, &q).max(0.0).sqrt().asinh()
}

/// Add the tube along `ch` from point `i0` to `i1`. `tol(k)` is how far (R) the shape may
/// be off at segment `k` (from point `k` to `k + 1`), and zero or less leaves it out.
fn add_tube(
    m: &mut MeshData,
    map: &M4,
    ch: &Chain,
    (i0, i1): (usize, usize),
    tint: f64,
    rscale: f64,
    tol: impl Fn(usize) -> f64,
) {
    let plan: Vec<(f64, usize)> = (i0..i1)
        .map(|k| {
            let t = tol(k);
            let sides = if t > 0.0 {
                sides_for(ch.rs[k].max(ch.rs[k + 1]), TUBE_ROUND * t).min(ch.sides)
            } else {
                0
            };
            (t, sides)
        })
        .collect();
    let r0 = ch.rs[0].max(0.02);
    let mut from = i0;
    while from < i1 {
        // a stretch with the same number of sides
        let sides = plan[from - i0].1;
        let mut to = from + 1;
        while to < i1 && plan[to - i0].1 == sides {
            to += 1;
        }
        let (start, end) = (from, to);
        from = to;
        if sides == 0 {
            continue;
        }
        // as thick on average as the round tube, not inside it everywhere
        let half = std::f64::consts::PI / sides as f64;
        let widen = rscale * half / half.sin();
        let base = m.pos.len() as i32;
        let (mut k, mut rows) = (start, 0);
        loop {
            let (r, col) = (ch.rs[k] * widen, bark_color(ch.rs[k], tint));
            let (c, s) = (r.cosh(), r.sinh());
            for ai in 0..=sides {
                let around = ai as f64 / sides as f64;
                let th = std::f64::consts::TAU * around;
                let u = lin(&ch.e1[k], th.cos(), &ch.e2[k], th.sin());
                let vi = m.vert(
                    &map.apply(&lin(&ch.pts[k], c, &u, s)),
                    &map.apply(&lin(&ch.pts[k], s, &u, c)),
                    col,
                    [(ch.s[k] / r0 * 1.5) as f32, around as f32, MAT_BARK],
                );
                m.ex[vi as usize][3] = r as f32;
            }
            rows += 1;
            if k == end {
                break;
            }
            k = next_ring(ch, k, end, |k| plan[k - i0].0);
        }
        m.grid(base, rows - 1, sides);
        // round off the end of the chain, if the end can be seen
        let (t, r) = (plan[end - 1 - i0].0, ch.rs[end] * rscale);
        if end == ch.pts.len() - 1 && r > t {
            let v0 = m.pos.len();
            let at = map.apply(&ch.pts[end]);
            let n = sides_for(r, LEAF_ROUND * t).min(round_sides(r, LEAF_SIDES));
            m.ball_low(&at, r, bark_color(ch.rs[end], tint), MAT_BARK, None, n);
            for e in &mut m.ex[v0..] {
                e[3] = r as f32;
            }
        }
    }
}

/// The farthest point after `k`, up to `end`, that a straight stretch of tube may lead to.
fn next_ring(ch: &Chain, k: usize, end: usize, tol: impl Fn(usize) -> f64) -> usize {
    let a = &ch.pts[k];
    let mut least = tol(k);
    let mut best = k + 1;
    for j in k + 2..=end.min(k + LONGEST) {
        least = least.min(tol(j - 1));
        let t = toward(a, &ch.pts[j]);
        let long = ch.s[j] - ch.s[k];
        // the edges are geodesics: between two rings they come nearer to the axis
        let (from, to) = (ch.rs[k].tanh(), ch.rs[j].tanh());
        let fits = (k + 1..j).all(|i| {
            let x = ch.s[i] - ch.s[k];
            let r = ((from * (long - x).sinh() + to * x.sinh()) / long.sinh()).atanh();
            off_line(&ch.pts[i], a, &t) + (ch.rs[i] - r).abs() <= least
        });
        if !fits {
            break;
        }
        best = j;
    }
    best
}

fn add_ball(m: &mut MeshData, map: &M4, b: &Ball, tol: f64) {
    let r = ball_look(b).0;
    let n = sides_for(r, LEAF_ROUND * tol).min(round_sides(r, LEAF_SIDES));
    m.clump(map, b, n, (n / 2).max(2));
}

/// How finely a piece at some distance is meshed. Level 0 is everything there is.
pub const FULL: u8 = 0;
/// Where level 1 begins, and how much further each next one does (R).
const LEVEL_FROM: f64 = 0.5;
const LEVEL_STEP: f64 = 0.5;
/// How much further than usual a level is kept, so moving to and fro changes nothing.
const LEVEL_SLACK: f64 = 0.2;

/// The nearest (R) that `level` is good for.
fn level_from(level: u8) -> f64 {
    match level {
        FULL => 0.0,
        n => LEVEL_FROM + LEVEL_STEP * (n - 1) as f64,
    }
}

/// The level for a piece at distance `d`, which has `now` at the moment.
pub fn level_at(d: f64, now: Option<u8>) -> u8 {
    let best = if d < LEVEL_FROM {
        FULL
    } else {
        1 + ((d - LEVEL_FROM) / LEVEL_STEP).floor().min(100.0) as u8
    };
    match now {
        Some(n) if d >= level_from(n) && d < level_from(n.saturating_add(1)) + LEVEL_SLACK => n,
        _ => best,
    }
}

/// Mesh one piece of a solid at `level`, in its chunk's chart. `bark` is whether to
/// include the tubes.
pub fn piece_at_level(
    t: &Solid,
    piece: &Piece,
    bark: bool,
    level: u8,
    detail: f64,
    rscale: f64,
) -> MeshData {
    if level == FULL {
        return mesh_piece(t, piece, bark, true, rscale);
    }
    let tol = detail * level_from(level).sinh();
    let mut m = MeshData::default();
    if bark {
        for &(ci, i0, i1) in &piece.runs {
            let ch = &t.chains[ci];
            add_tube(&mut m, &piece.map, ch, (i0, i1), t.tint, rscale, |k| {
                if ch.rs[k].max(ch.rs[k + 1]) > tol {
                    tol
                } else {
                    0.0
                }
            });
        }
    }
    for b in piece.balls.iter().map(|&i| &t.balls[i]) {
        if ball_look(b).0 > tol {
            add_ball(&mut m, &piece.map, b, tol);
        }
    }
    m
}

/// Who looks at a tree from afar, in the chart of its slot.
pub struct Viewer {
    pub at: V4,
    pub detail: f64,
    /// Nothing farther (R) than this is drawn.
    pub sight: f64,
    /// The mesh is to stay good while the viewer moves this far (R).
    pub margin: f64,
}

impl Viewer {
    /// How far the viewer has to come before something of radius `r` at distance `d` is
    /// seen. Negative: it is.
    fn missing(&self, d: f64, r: f64) -> f64 {
        (d - self.sight).max(d - (r / self.detail).asinh())
    }
    /// How far off a shape at distance `d` may be.
    fn tolerance(&self, d: f64) -> f64 {
        self.detail * (d - self.margin).max(0.05).sinh()
    }
}

/// The distance of each segment of a limb from the viewer: never more than the true one.
fn segments(pts: &[V4], at: &V4) -> Vec<f64> {
    let d: Vec<f64> = pts.iter().map(|p| hdist(p, at)).collect();
    pts.windows(2)
        .zip(d.windows(2))
        .map(|(p, d)| (d[0].min(d[1]) - 0.5 * hdist(&p[0], &p[1])).max(0.0))
        .collect()
}

/// What of a tree can be seen.
struct Look<'a> {
    v: &'a Viewer,
    /// How far (R) the viewer must come before something else is seen.
    missing: f64,
    any: bool,
}

impl<'a> Look<'a> {
    fn new(v: &'a Viewer) -> Look<'a> {
        Look {
            v,
            missing: f64::INFINITY,
            any: false,
        }
    }
    fn see(&mut self, d: f64, r: f64) -> bool {
        let missing = self.v.missing(d, r);
        let seen = missing < self.v.margin;
        if seen {
            self.any = true;
        } else {
            self.missing = self.missing.min(missing);
        }
        seen
    }
    fn limb(&mut self, pts: &[V4], rs: &[f64]) -> bool {
        let mut any = false;
        for (k, d) in segments(pts, &self.v.at).into_iter().enumerate() {
            any |= self.see(d, rs[k].max(rs[k + 1]));
        }
        any
    }
}

/// What came of drawing a tree from afar.
#[derive(Clone, Copy, Debug)]
pub struct Drawn {
    /// Whether there was anything to draw.
    pub any: bool,
    /// How far (R) the viewer may move before it has to be looked at again.
    pub good_for: f64,
}

/// Add a tree that was generated in full to `m`, as seen from far away. `map` takes the
/// slot's chart to the mesh's.
pub fn far_solid(m: &mut MeshData, map: &M4, t: &Solid, v: &Viewer) -> Drawn {
    let mut look = Look::new(v);
    let seen: Vec<&Chain> = t
        .chains
        .iter()
        .filter(|c| look.limb(&c.pts, &c.rs))
        .collect();
    far_mesh(m, map, &seen, &t.balls, t.tint, look)
}

/// The same for a tree nobody has been near: grown for this and forgotten.
pub fn far_growth(
    m: &mut MeshData,
    map: &M4,
    params: &WorldParams,
    slot: Cell,
    v: &Viewer,
) -> Drawn {
    let mut look = Look::new(v);
    let g = grow(params, slot);
    let seen: Vec<Chain> = g
        .limbs
        .into_iter()
        .filter(|(pts, rs)| look.limb(pts, rs))
        .filter_map(|(pts, rs)| make_chain(pts, rs))
        .collect();
    let seen: Vec<&Chain> = seen.iter().collect();
    far_mesh(m, map, &seen, &g.balls, g.tint, look)
}

fn far_mesh(
    m: &mut MeshData,
    map: &M4,
    chains: &[&Chain],
    balls: &[Ball],
    tint: f64,
    mut look: Look,
) -> Drawn {
    let v = look.v;
    let first = m.pos.len();
    for ch in chains {
        let d = segments(&ch.pts, &v.at);
        let all = (0, ch.pts.len() - 1);
        add_tube(m, map, ch, all, tint, 1.0, |k| {
            if v.missing(d[k], ch.rs[k].max(ch.rs[k + 1])) < v.margin {
                v.tolerance(d[k])
            } else {
                0.0
            }
        });
    }
    for b in balls {
        let d = (hdist(&b.c, &v.at) - b.r).max(0.0);
        if look.see(d, ball_look(b).0) {
            add_ball(m, map, b, v.tolerance(d));
        }
    }
    m.parts.extend(Around::around(&m.pos[first..]));
    Drawn {
        any: look.any,
        good_for: if look.any { v.margin } else { look.missing },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solid::spawn_slot;
    use crate::tree::generate;

    /// The straight edges of a stretch of tube are geodesics, which come nearer to the axis
    /// in the middle. They too stay as close to the limb as was asked for.
    #[test]
    fn long_stretches_keep_their_thickness() {
        let params = WorldParams::default();
        let mut skipped = 0;
        for slot in (-3..=3).flat_map(|i| (-3..=3).map(move |j| (i, j))) {
            let s = spawn_slot();
            let t = generate(&params, Cell::new(s.i + slot.0, s.j + slot.1, s.k));
            for (ch, d) in t
                .chains
                .iter()
                .flat_map(|c| [1.0, 2.0, 3.0, 5.0].map(|d| (c, d)))
            {
                let tol = params.detail * f64::sinh(d);
                let (mut k, end) = (0, ch.pts.len() - 1);
                while k < end {
                    let j = next_ring(ch, k, end, |_| tol);
                    let a = &ch.pts[k];
                    let along = toward(a, &ch.pts[j]);
                    let side = complete_basis(a, &[along])[1];
                    let from = exp_map(a, &side, ch.rs[k]);
                    let to = exp_map(&ch.pts[j], &side, ch.rs[j]);
                    let (dir, long) = (toward(&from, &to), hdist(&from, &to));
                    for i in k + 1..j {
                        // the point of the edge beside point i
                        let x = |q: &V4| (mdot(q, &along) / -mdot(q, a)).atanh();
                        let want = x(&ch.pts[i]);
                        let edge = (0..=400)
                            .map(|n| exp_map(&from, &dir, long * n as f64 / 400.0))
                            .min_by(|p, q| (x(p) - want).abs().total_cmp(&(x(q) - want).abs()))
                            .unwrap();
                        let thick = off_line(&edge, a, &along);
                        let off = off_line(&ch.pts[i], a, &along) + (ch.rs[i] - thick).abs();
                        assert!(off < 1.1 * tol + 1e-4, "{off} off at {d} R, {tol} allowed");
                        skipped += 1;
                    }
                    k = j;
                }
            }
        }
        assert!(skipped > 200, "only {skipped} points were left out");
    }
}
