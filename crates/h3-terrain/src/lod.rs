//! Level of detail for branches and leaves: meshes only as fine as they can be seen.
//!
//! Everything follows from one angle, `WorldParams::detail`. At distance d (R) a length x
//! covers the angle x / sinh d, so a branch or leaf thinner than `detail · sinh d` is
//! left out, and the sides and bends of the rest are as few as keep the shape within that
//! of the real one. sinh d grows like e^d: every R further away needs a third of the
//! triangles, and there is seven times as much to see.

use crate::cuts::Gap;
use crate::features::Feature;
use crate::fruit_mesh;
use crate::fruits::hangs;
use crate::lorentz::*;
use crate::mesh::{self, *};
use crate::params::WorldParams;
use crate::shine::Shine;
use crate::solid::{make_chain, Ball, BallKind, Chain, Grain, Piece, Solid};
use crate::tiling::*;
use crate::tree::{around_limbs, grow_bare, largest_fruit, Fruits};
use h3_space::cull::Ball as Around;
use std::f64::consts::TAU;

/// Numbers of sides a coarse tube can have. Few steps, so one rarely changes along a limb.
const SIDES: [usize; 7] = [4, 6, 8, 12, 16, 24, 36];
/// At most this many turtle steps become one straight stretch of tube.
const LONGEST: usize = 12;
/// How much farther from round than its tolerance a shape's sides may be: a tube is
/// widened to its average thickness, which halves the error, and a leaf is a lump anyway.
const TUBE_ROUND: f64 = 2.0;
const LEAF_ROUND: f64 = 4.0;
/// A limb thinner than this many times its tolerance is flat when seen from afar, and a
/// clump or fruit smaller than that is a single triangle.
const THIN: f64 = 1.5;
const TINY: f64 = 3.0;
/// Sides of the end of a limb that is far away, and of the leaves out there.
const LEAF_SIDES: usize = 14;
/// How many times farther off than its viewer moves a clump or fruit has to be to show
/// one side only: they never look past its rim then.
pub(crate) const ONE_SIDE: f64 = 2.5;
/// And how small (radius over distance) it has to look: such a side is a flat fan, and the
/// paint on a large one would run in rings.
const FAN: f64 = 0.06;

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
    grain: &Grain,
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
    let r0 = ch.bark_scale(grain);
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
            let (r, col) = (ch.rs[k] * widen, bark_color(ch.rs[k], grain));
            let (c, s) = (r.cosh(), r.sinh());
            for ai in 0..=sides {
                let around = ai as f64 / sides as f64;
                let th = std::f64::consts::TAU * around;
                let u = lin(&ch.e1[k], th.cos(), &ch.e2[k], th.sin());
                let vi = m.vert(
                    &map.apply(&lin(&ch.pts[k], c, &u, s)),
                    &map.apply(&lin(&ch.pts[k], s, &u, c)),
                    col,
                    [(ch.s[k] / r0 * 1.5) as f32, around as f32, bark_look(grain)],
                );
                m.ex[vi as usize][3] = r as f32;
                m.ex[vi as usize][4] = ch.run[k] as f32;
            }
            rows += 1;
            if k == end {
                break;
            }
            k = next_ring(ch, k, end, |k| plan[k - i0].0);
        }
        m.grid(base, rows - 1, sides);
        // round off the end of the chain, if the end can be seen
        let t = plan[end - 1 - i0].0;
        if end == ch.pts.len() - 1 && ch.rs[end] * rscale > t {
            cap(m, map, ch, grain, t, rscale);
        }
    }
}

/// The side of a limb that faces `v`, from point `i0` to `i1`, for one that is far away.
/// Segments that `v` can't see are left out.
fn add_strip(
    m: &mut MeshData,
    map: &M4,
    ch: &Chain,
    (i0, i1): (usize, usize),
    grain: &Grain,
    rscale: f64,
    v: &Viewer,
) {
    let wide = |k: usize| ch.rs[k].max(ch.rs[k + 1]);
    let plan: Vec<(f64, usize)> = segments(&ch.pts[i0..=i1], &v.at)
        .into_iter()
        .zip(i0..i1)
        .map(|(d, k)| {
            if v.missing(d, wide(k)) >= v.margin {
                return (0.0, 0);
            }
            let tol = v.tolerance(d);
            let half = sides_for(wide(k), TUBE_ROUND * tol).min(ch.sides) / 2;
            (tol, if wide(k) < THIN * tol { 1 } else { half })
        })
        .collect();
    let r0 = ch.bark_scale(grain);
    let (mut from, mut turn) = (i0, 0.0);
    while from < i1 {
        // a stretch with the same number of columns
        let cols = plan[from - i0].1;
        let end = (from + 1..i1)
            .find(|&k| plan[k - i0].1 != cols)
            .unwrap_or(i1);
        let start = std::mem::replace(&mut from, end);
        if cols == 0 {
            continue;
        }
        let base = m.pos.len() as i32;
        let (mut k, mut rows) = (start, 0);
        loop {
            let (p, r, col) = (&ch.pts[k], ch.rs[k] * rscale, bark_color(ch.rs[k], grain));
            let (e1, e2) = (&ch.e1[k], &ch.e2[k]);
            // which way round the limb the viewer is, close to where it was
            let to = toward(p, &v.at);
            let now = mdot(&to, e2).atan2(mdot(&to, e1)) / TAU;
            turn = now + (turn - now).round();
            for c in 0..=cols {
                let side = 0.5 * c as f64 / cols as f64 - 0.25;
                // a flat strip is shaded as if it were round, too
                let face = if cols == 1 { 0.5 * side } else { side };
                let at = |x: f64| lin(e1, (TAU * (turn + x)).cos(), e2, (TAU * (turn + x)).sin());
                let (out, face) = (at(side), at(face));
                let along = (ch.s[k] / r0 * 1.5) as f32;
                let i = m.vert(
                    &map.apply(&lin(p, r.cosh(), &out, r.sinh())),
                    &map.apply(&lin(p, r.sinh(), &face, r.cosh())),
                    col,
                    [along, (turn + side) as f32, bark_look(grain)],
                );
                m.ex[i as usize][3] = r as f32;
                m.ex[i as usize][4] = ch.run[k] as f32;
            }
            rows += 1;
            if k == end {
                break;
            }
            k = next_ring(ch, k, end, |k| plan[k - i0].0);
        }
        m.grid(base, rows - 1, cols);
        let tol = plan[end - 1 - i0].0;
        if end == ch.pts.len() - 1 && ch.rs[end] * rscale > tol {
            // round off the end, if it can be seen
            cap(m, map, ch, grain, tol, rscale);
        }
    }
}

/// Round off the end of a limb.
fn cap(m: &mut MeshData, map: &M4, ch: &Chain, grain: &Grain, tol: f64, rscale: f64) {
    let (v0, end) = (m.pos.len(), ch.pts.len() - 1);
    let r = ch.rs[end] * rscale;
    let n = sides_for(r, LEAF_ROUND * tol).min(round_sides(r, LEAF_SIDES));
    let col = bark_color(ch.rs[end], grain);
    m.ball_low(&map.apply(&ch.pts[end]), r, col, bark_look(grain), None, n);
    for e in &mut m.ex[v0..] {
        e[3] = r as f32;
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

/// How finely a piece at some distance is meshed. Level 0 is everything there is.
pub const FULL: u8 = 0;
/// Where level 1 begins, and how much further each next one does (R).
const LEVEL_FROM: f64 = 0.5;
const LEVEL_STEP: f64 = 0.5;
/// How much further than usual a level is kept, so moving to and fro changes nothing.
const LEVEL_SLACK: f64 = 0.2;

/// Pieces of this level and those after it are only seen from one side.
pub const FACING: u8 = 2;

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

/// Mesh one piece of a solid at `level`, in its chunk's chart, for `v` to look at, with
/// these `gaps` in its limbs.
pub fn piece_seen(
    t: &Solid,
    piece: &Piece,
    gaps: &[Gap],
    level: u8,
    rscale: f64,
    v: &Viewer,
) -> MeshData {
    let mut m = MeshData::default();
    let bark = piece.runs_but(gaps);
    if level == FULL {
        m = mesh_piece(t, piece, &bark, false, rscale);
    } else {
        let tol = v.detail * level_from(level).sinh();
        for &(ci, i0, i1) in &bark {
            let ch = &t.chains[ci];
            if level < FACING {
                add_tube(&mut m, &piece.map, ch, (i0, i1), &t.grain, rscale, |k| {
                    if ch.rs[k].max(ch.rs[k + 1]) > tol {
                        tol
                    } else {
                        0.0
                    }
                });
            } else {
                add_strip(&mut m, &piece.map, ch, (i0, i1), &t.grain, rscale, v);
            }
        }
    }
    for gap in gaps {
        let ch = &t.chains[gap.stretch.0];
        mesh::add_open_stretch(&mut m, &piece.map, ch, gap, &t.grain, rscale);
    }
    for b in piece.balls.iter().map(|&i| &t.balls[i]) {
        let d = (hdist(&b.c, &v.at) - b.r).max(0.0);
        let lump = matches!(b.kind, BallKind::Burl | BallKind::Resin);
        if lump && gaps.iter().any(|g| g.swallows(&b.c, b.r)) {
            continue;
        }
        if v.missing(d, ball_look(b, &t.grain).0) < v.margin {
            let first = m.pos.len();
            add_ball(&mut m, &piece.map, b, &t.grain, d, v);
            if b.kind == BallKind::Leaf && level == FULL {
                clear_halls(&mut m, first, &piece.map, b, &t.halls);
            }
        }
    }
    m
}

/// Thick limbs lie in the leaves, and some are hollow. Leave out what of the clump `b`,
/// whose corners begin at `first`, is inside. The triangles around are cut smaller, along
/// the same planes, so nothing else changes.
fn clear_halls(m: &mut MeshData, first: usize, map: &M4, b: &Ball, halls: &[Feature]) {
    /// How large a triangle at the edge may be, next to the limb: it reaches that far in.
    const FINE: f64 = 0.2;
    /// What is this near to the edge goes too: it is still in the wood.
    const EDGE: f64 = 0.08;
    let near: Vec<(Feature, f64)> = (halls.iter())
        .filter(|h| h.sdf(&b.c) < 1.3 * b.r)
        .map(|h| (h.transformed(map), h.thick()))
        .collect();
    if near.is_empty() {
        return;
    }
    let from = m.idx.iter().position(|i| *i as usize >= first);
    let Some(from) = from else { return };
    let mut todo = m.idx.split_off(from);
    while let Some(c) = todo.pop() {
        let (b, a) = (todo.pop().unwrap(), todo.pop().unwrap());
        let at = |i: i32| hnorm(&m.pos[i as usize].map(|x| x as f64));
        let p = [at(a), at(b), at(c)];
        let mid = hnorm(&add(&add(&p[0], &p[1]), &p[2]));
        let wide = p.iter().map(|p| hdist(p, &mid)).fold(0.0, f64::max);
        let (mut inside, mut cut) = (false, false);
        for (h, r) in &near {
            let out = h.sdf(&mid);
            inside |= p.iter().all(|p| h.sdf(p) < EDGE * r);
            cut |= out.abs() < wide && wide > FINE * r;
        }
        if cut && !inside {
            let [ab, bc, ca] = [(a, b), (b, c), (c, a)].map(|(a, b)| m.halfway(a, b));
            todo.extend([a, ab, ca, ab, b, bc, ca, bc, c, ab, bc, ca]);
        } else if !inside {
            m.idx.extend([a, b, c]);
        }
    }
}

/// Add a clump or fruit at distance `d`: all of it, or from farther off the side that
/// faces `v`.
fn add_ball(m: &mut MeshData, map: &M4, b: &Ball, grain: &Grain, d: f64, v: &Viewer) {
    let (r, tol) = (ball_look(b, grain).0, v.tolerance(d));
    // only leaves have a ragged outline
    let round = match b.kind {
        BallKind::Leaf => LEAF_ROUND,
        _ => TUBE_ROUND,
    };
    if d > ONE_SIDE * v.margin && r < FAN * (d - v.margin).sinh() {
        let sides = if r < TINY * tol {
            3
        } else {
            sides_for(r, round * tol).min(round_sides(r, LEAF_SIDES))
        };
        m.puff(map, b, grain, &v.at, sides);
    } else {
        let n = sides_for(r, round * tol).min(match b.kind {
            BallKind::Leaf => round_sides(r, mesh::LEAF_SIDES),
            _ if hangs(b.kind) => fruit_mesh::sides(r),
            _ => mesh::BALL_SIDES,
        });
        m.clump(map, b, grain, n, (n / 2).max(2));
    }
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
    /// Nothing was drawn, because it has fruits that would be seen and aren't known.
    pub bare: bool,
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
    far_mesh(m, map, &seen, &t.balls, &t.grain, &t.shine, look)
}

/// The same for a tree nobody has been near: grown for this and forgotten. Its fruits take
/// ten times as long to grow as all the rest, so somebody has to keep them.
pub fn far_growth(
    m: &mut MeshData,
    map: &M4,
    params: &WorldParams,
    slot: Cell,
    fruits: Option<&Fruits>,
    v: &Viewer,
) -> Drawn {
    let mut look = Look::new(v);
    let g = grow_bare(params, slot);
    let fruit = largest_fruit(params, slot);
    if fruits.is_none() && fruit > 0.0 {
        let around = around_limbs(params, slot);
        let near = |d: &f64| v.missing(d - around, fruit) < v.margin;
        let mut limbs = g.limbs.iter();
        if limbs.any(|(pts, _)| segments(pts, &v.at).iter().any(near)) {
            return Drawn {
                any: false,
                good_for: 0.0,
                bare: true,
            };
        }
    }
    let seen: Vec<Chain> = g
        .limbs
        .into_iter()
        .filter(|(pts, rs)| look.limb(pts, rs))
        .filter_map(|(pts, rs)| make_chain(pts, rs, &g.grain))
        .collect();
    let seen: Vec<&Chain> = seen.iter().collect();
    let mut balls = g.balls;
    balls.extend(fruits.iter().flat_map(|f| f.balls()));
    let shine = match fruits {
        None if fruit > 0.0 => Shine::unknown(g.moon),
        _ => Shine::of(&balls, g.moon),
    };
    far_mesh(m, map, &seen, &balls, &g.grain, &shine, look)
}

fn far_mesh(
    m: &mut MeshData,
    map: &M4,
    chains: &[&Chain],
    balls: &[Ball],
    grain: &Grain,
    shine: &Shine,
    mut look: Look,
) -> Drawn {
    let v = look.v;
    let first = m.pos.len();
    for ch in chains {
        add_strip(m, map, ch, (0, ch.pts.len() - 1), grain, 1.0, v);
    }
    for b in balls {
        let d = (hdist(&b.c, &v.at) - b.r).max(0.0);
        if look.see(d, ball_look(b, grain).0) {
            add_ball(m, map, b, grain, d, v);
        }
    }
    shine.light(m, map, first);
    m.parts.extend(Around::around(&m.pos[first..]));
    Drawn {
        any: look.any,
        good_for: if look.any { v.margin } else { look.missing },
        bare: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fruit_mesh::{MAT_FLOWER, MAT_FRUIT, MAT_UNRIPE};
    use crate::solid::spawn_slot;
    use crate::tree::generate;

    /// No leaf is in a hollow limb, and none is missing anywhere else.
    #[test]
    fn hollows_are_free_of_leaves() {
        let mut t = generate(&crate::params::WorldParams::default(), spawn_slot());
        let halls = std::mem::take(&mut t.halls);
        let v = Viewer {
            at: t.root,
            detail: 0.002,
            sight: 7.0,
            margin: 0.0,
        };
        // the leaves there are around hollows: how large in all, and where each is
        let leaves = |t: &Solid| {
            let (mut sum, mut mids) = (0.0, vec![]);
            for piece in &t.pieces {
                let m = piece_seen(t, piece, &[], FULL, 1.0, &v);
                let halls: Vec<Feature> = halls.iter().map(|h| h.transformed(&piece.map)).collect();
                for i in m.idx.chunks(3) {
                    if m.ex[i[0] as usize][2] != mesh::MAT_LEAF {
                        continue;
                    }
                    let at = |i: i32| hnorm(&m.pos[i as usize].map(|x| x as f64));
                    let p = [at(i[0]), at(i[1]), at(i[2])];
                    let mid = hnorm(&add(&add(&p[0], &p[1]), &p[2]));
                    let deep = halls.iter().map(|h| h.sdf(&mid) / h.thick());
                    let deep = deep.fold(f64::MAX, f64::min);
                    let [a, b, c] = [(0, 1), (1, 2), (2, 0)].map(|(i, j)| hdist(&p[i], &p[j]));
                    let s = 0.5 * (a + b + c);
                    sum += (s * (s - a) * (s - b) * (s - c)).max(0.0).sqrt();
                    mids.push(deep);
                }
            }
            (sum, mids)
        };
        let (before, all) = leaves(&t);
        t.halls = halls.clone();
        let (after, now) = leaves(&t);
        assert!(all.iter().any(|d| *d < -0.5), "none was in there anyway");
        assert!(now.iter().all(|d| *d > -0.2));
        // the hollows are a tiny part of the crown
        assert!(after < before && after > 0.98 * before, "{before} {after}");
        assert!(now.len() < 2 * all.len(), "{} {}", all.len(), now.len());
    }

    /// A picture `N` points wide, 35 degrees across: the material (bark, leaf, fruit) of
    /// what is nearest at each.
    const N: usize = 120;
    struct Picture {
        near: Vec<f64>,
        what: Vec<u8>,
    }

    impl Picture {
        fn new() -> Picture {
            Picture {
                near: vec![f64::MAX; N * N],
                what: vec![0; N * N],
            }
        }
        /// Add what of a mesh is `wanted`. `to_eye` takes its points to the chart of
        /// someone at the origin who looks along z.
        fn add(&mut self, m: &MeshData, to_eye: &M4, wanted: impl Fn(u8) -> bool) {
            let screen = |p: &[f32; 4]| {
                let [x, y, z, w] = to_eye.apply(&p.map(|x| x as f64));
                let wide = N as f64 / 2.0 / 17.5f64.to_radians().tan();
                [x / z * wide, y / z * wide]
                    .map(|x| x + N as f64 / 2.0)
                    .into_iter()
                    .chain([z, w])
                    .collect::<Vec<f64>>()
            };
            let pts: Vec<_> = m.pos.iter().map(screen).collect();
            for t in m.idx.chunks(3) {
                let [a, b, c] = [0, 1, 2].map(|i| &pts[t[i] as usize]);
                let what = match m.ex[t[0] as usize][2] {
                    MAT_LEAF => 2,
                    MAT_GLOW | MAT_FRUIT | MAT_UNRIPE => 3,
                    // they only stand in the way
                    MAT_FLOWER => 4,
                    _ => 1,
                };
                if a[2].min(b[2]).min(c[2]) < 0.05 || !wanted(what) {
                    continue;
                }
                let far = (a[3] + b[3] + c[3]) / 3.0;
                let side = |p: &[f64], q: &[f64], x: f64, y: f64| {
                    (q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0])
                };
                let range = |i: usize| {
                    let (lo, hi) = (a[i].min(b[i]).min(c[i]), a[i].max(b[i]).max(c[i]));
                    (lo - 0.5).ceil().max(0.0) as usize
                        ..((hi + 0.5).floor().max(0.0) as usize).min(N)
                };
                for (i, j) in range(1).flat_map(|j| range(0).map(move |i| (i, j))) {
                    let (x, y) = (i as f64 + 0.5, j as f64 + 0.5);
                    let s = [side(a, b, x, y), side(b, c, x, y), side(c, a, x, y)];
                    let inside = s.iter().all(|s| *s >= 0.0) || s.iter().all(|s| *s <= 0.0);
                    if inside && far < self.near[j * N + i] {
                        (self.near[j * N + i], self.what[j * N + i]) = (far, what);
                    }
                }
            }
        }
    }

    /// From afar a tree looks like the whole tree does: the sides that face you are all
    /// there, as wide as they should be, and the fruits are where they hang.
    #[test]
    fn far_trees_look_like_the_whole_tree() {
        let params = WorldParams::default();
        let t = generate(&params, spawn_slot());
        let ch = crate::tree::first_limb(&params, t.slot).unwrap();
        let k = ch.pts.len() / 2;
        let fruits = Fruits::of(&params, t.slot);
        let (mut seen, mut glow) = ([0.0; 4], [0.0; 2]);
        for away in [1.2, 2.0, 3.0] {
            let at = exp_map(&ch.pts[k], &ch.e1[k], away);
            let z = toward(&at, &ch.pts[k]);
            let [_, x, y] = complete_basis(&at, &[z]);
            let to_eye = M4::from_cols([x, y, z, at]).linv();
            // all of it, and the fruits alone: most hang behind leaves
            let views: [fn(u8) -> bool; 2] = [|_| true, |what| what == 3];
            let whole = views.map(|wanted| {
                let mut whole = Picture::new();
                for pc in &t.pieces {
                    let m = mesh_piece(&t, pc, &pc.runs, true, 1.0);
                    whole.add(&m, &to_eye.mul(&chart_map(pc.chunk, t.slot)), wanted);
                }
                whole.what
            });
            let v = Viewer {
                at,
                detail: params.detail,
                sight: params.sight(),
                margin: 0.4,
            };
            let (mut solid, mut grown) = (MeshData::default(), MeshData::default());
            far_solid(&mut solid, &M4::IDENTITY, &t, &v);
            let fruits = Some(&fruits);
            far_growth(&mut grown, &M4::IDENTITY, &params, t.slot, fruits, &v);
            for (m, n) in [&solid, &grown].into_iter().flat_map(|m| [(m, 0), (m, 1)]) {
                let mut far = Picture::new();
                far.add(m, &to_eye, views[n]);
                for what in 1..=3 {
                    let count = |f: &dyn Fn(u8, u8) -> bool| {
                        let both = whole[n].iter().zip(&far.what);
                        both.filter(|x| f(*x.0, *x.1)).count() as f64
                    };
                    let has = count(&|a, _| a == what);
                    let now = count(&|_, b| b == what);
                    let same = count(&|a, b| a == what && b == what);
                    // the rims are off by a point here and there
                    let rim = 3.0 * has.sqrt();
                    seen[what as usize] += has;
                    if n == 1 {
                        glow = [glow[0] + has, glow[1] + now];
                    }
                    let told = format!("{away} R, view {n}, {what}: {has}, {now}, {same}");
                    // clumps of leaves are a little small, in favour of how they are painted
                    let most = if what == 2 { 0.9 } else { 0.95 };
                    assert!(same >= most * has - rim, "something is missing: {told}");
                    assert!(now <= 1.05 * has + rim, "something is too large: {told}");
                }
            }
        }
        assert!(seen[1] > 500.0 && seen[2] > 500.0, "{seen:?}");
        // they give as much light as round ones
        let share = glow[1] / glow[0];
        assert!(share > 0.85 && share < 1.15, "fruits: {glow:?}");
    }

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
