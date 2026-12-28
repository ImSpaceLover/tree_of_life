//! What there is on a branch besides its bark: lumps that stand out of it, holes that go
//! in, and resin that ran down it.
//!
//! The ground is made in this order: the branches with their bark, then the lumps, which
//! melt into them; then the holes are cut; then comes the resin, which may hang into one.
//! Which features a tree has is up to its generator.

use crate::lorentz::*;
use h3_space::exact;

/// How round the edge of a hole is, and how far resin melts into what it lies on (R).
const EDGE: f64 = 0.0012;
pub const RUN: f64 = 0.0006;
/// Several that melt together are nearer than each of them, by less than this.
const MELT: f64 = 0.01;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stuff {
    /// The swelling around a place where a branch was: bark like the rest.
    Knot,
    /// A lump of wood with a denser grain, under bark.
    Burl,
    /// Nothing: it is cut out of the wood.
    Hole,
    /// It lies on the bark.
    Resin,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shape {
    /// A rod so long.
    Rod(f64),
    /// A ring so wide, square to its direction.
    Ring(f64),
}

/// One rod, ball or ring, in some cell's chart.
#[derive(Clone, Copy, Debug)]
pub struct Feature {
    pub stuff: Stuff,
    shape: Shape,
    /// Where it begins, and the unit tangent there along it. For a ring: its middle, and
    /// where it faces.
    pub at: V4,
    along: V4,
    /// How thick it is at both ends.
    r: [f64; 2],
    /// How far from each other it and the ones before it melt together.
    melt: f64,
    /// A ball around all of it: middle, cosh and sinh of the radius, with room to melt.
    around: (V4, f64, f64),
}

/// What the features make of the ground at a point.
#[derive(Clone, Copy, Debug)]
pub struct Shaped {
    /// The distance to the ground, features and all.
    pub f: f64,
    /// The same as if nothing were cut out and no resin had run.
    pub whole: f64,
    pub burl: bool,
    /// How much farther away resin that ran down is than the wood under it: below 0 it is
    /// resin.
    pub resin: f64,
}

impl Shaped {
    pub fn plain(f: f64) -> Shaped {
        Shaped {
            f,
            whole: f,
            burl: false,
            resin: crate::field::FAR,
        }
    }
}

impl Feature {
    /// Whether any of it may be within `far` (R) of `p`.
    pub fn near(&self, p: &V4, far: f64) -> bool {
        let (middle, ch, sh) = self.around;
        -mdot(p, &middle) < ch * far.cosh() + sh * far.sinh()
    }

    fn new(stuff: Stuff, shape: Shape, at: V4, along: V4, r: [f64; 2], melt: f64) -> Feature {
        let mut x = Feature {
            stuff,
            shape,
            at,
            along,
            r,
            melt,
            around: (at, 1.0, 0.0),
        };
        let (mid, r) = x.bound();
        // so much more that rounding leaves nothing out
        let r = r + melt + 1e-7;
        x.around = (mid, r.cosh(), r.sinh());
        x
    }
    pub fn rod(stuff: Stuff, a: V4, b: V4, r: [f64; 2], melt: f64) -> Feature {
        Feature::new(
            stuff,
            Shape::Rod(exact::hdist(&a, &b)),
            a,
            toward(&a, &b),
            r,
            melt,
        )
    }
    pub fn ball(stuff: Stuff, c: V4, r: f64, melt: f64) -> Feature {
        let along = complete_basis(&c, &[])[0];
        Feature::new(stuff, Shape::Rod(0.0), c, along, [r; 2], melt)
    }
    /// A ring around `c`, `wide` in radius and `r` thick, that faces along `out`.
    pub fn ring(stuff: Stuff, c: V4, out: V4, wide: f64, r: f64, melt: f64) -> Feature {
        Feature::new(stuff, Shape::Ring(wide), c, out, [r; 2], melt)
    }
    /// Whether no part of it, nor what it melts with, is within the distance of which `ch`
    /// and `sh` are the hyperbolic cosine and sine. That takes no more than products.
    #[inline]
    fn beyond(&self, p: &V4, (ch, sh): (f64, f64)) -> bool {
        let (mid, c, s) = &self.around;
        -mdot(p, mid) > ch * c + sh * s
    }
    pub fn transformed(&self, m: &M4) -> Feature {
        Feature {
            at: hnorm(&m.apply(&self.at)),
            along: snorm(&m.apply(&self.along)),
            around: (
                hnorm(&m.apply(&self.around.0)),
                self.around.1,
                self.around.2,
            ),
            ..*self
        }
    }
    #[cfg(test)]
    pub fn is_ring(&self) -> bool {
        matches!(self.shape, Shape::Ring(_))
    }
    /// Where a rod ends.
    #[cfg(test)]
    pub fn end(&self) -> V4 {
        match self.shape {
            Shape::Rod(len) => exp_map(&self.at, &self.along, len),
            Shape::Ring(_) => self.at,
        }
    }
    /// How thick it is where it is thickest.
    pub fn thick(&self) -> f64 {
        self.r[0].max(self.r[1])
    }
    pub fn sdf(&self, p: &V4) -> f64 {
        match self.shape {
            Shape::Rod(len) => {
                let (x, y) = (-mdot(p, &self.at), mdot(p, &self.along));
                let t = (y / x).clamp(-0.999_999_9, 0.999_999_9).atanh();
                let t = t.clamp(0.0, len);
                let q = lin(&self.at, t.cosh(), &self.along, t.sinh());
                let r = self.r[0] + (self.r[1] - self.r[0]) * t / len.max(1e-9);
                hdist(p, &q) - r
            }
            Shape::Ring(wide) => {
                // how far from its plane, and there how far from its middle
                let h = mdot(p, &self.along);
                let on = hnorm(&lin(p, 1.0, &self.along, -h));
                let off = hdist(&on, &self.at) - wide;
                ((1.0 + h * h).sqrt() * off.cosh()).max(1.0).acosh() - self.r[0]
            }
        }
    }
    /// A ball around all of it.
    pub fn bound(&self) -> (V4, f64) {
        let r = self.r[0].max(self.r[1]);
        match self.shape {
            Shape::Rod(len) => (exp_map(&self.at, &self.along, 0.5 * len), 0.5 * len + r),
            Shape::Ring(wide) => (self.at, wide + r),
        }
    }
    /// How fast the distance to it can change.
    fn steep(&self) -> f64 {
        match self.shape {
            Shape::Rod(len) => ((self.r[1] - self.r[0]) / len.max(1e-9)).hypot(1.0),
            Shape::Ring(_) => 1.0,
        }
    }
    /// The numbers that tell it from others.
    pub fn numbers(&self) -> [f64; 13] {
        let [a, b, c, d] = self.at;
        let [x, y, z, w] = self.along;
        let (kind, long) = match self.shape {
            Shape::Rod(l) => (0.0, l),
            Shape::Ring(l) => (1.0, l),
        };
        let stuff = self.stuff as u8 as f64;
        let [r, s] = self.r;
        [
            a,
            b,
            c,
            d,
            x,
            y,
            z,
            w,
            long,
            r,
            s,
            self.melt,
            2.0 * stuff + kind,
        ]
    }
}

/// The smaller of two distances, rounded where they are within `k` of each other.
#[inline]
pub fn smin(a: f64, b: f64, k: f64) -> f64 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

/// Both of `x`, for the price of one.
#[inline]
fn cosh_sinh(x: f64) -> (f64, f64) {
    let (e, back) = (x.exp(), (-x).exp());
    (0.5 * (e + back), 0.5 * (e - back))
}

/// The union of `f` and those features that are `of` some stuff. Those farther than `most`
/// don't matter and may be left out. Shows `see` each that is nearer than all before.
#[inline]
fn union(
    features: &[Feature],
    p: &V4,
    mut f: f64,
    most: f64,
    of: impl Fn(Stuff) -> bool,
    mut see: impl FnMut(Stuff),
) -> f64 {
    let mut within = cosh_sinh(f.min(most));
    for x in features.iter().filter(|x| of(x.stuff)) {
        if x.beyond(p, within) {
            continue;
        }
        let g = x.sdf(p);
        if g >= f + x.melt {
            continue;
        }
        if g < f {
            see(x.stuff);
        }
        f = smin(f, g, x.melt);
        within = cosh_sinh(f.min(most));
    }
    f
}

/// The ground at `p`, where the branches alone are `f` away.
pub fn shape(features: &[Feature], p: &V4, f: f64) -> Shaped {
    // most ground has none of them near
    let most = cosh_sinh(f.abs() + MELT + EDGE + RUN);
    if features.iter().all(|x| x.beyond(p, most)) {
        return Shaped::plain(f);
    }
    let lump = |s| matches!(s, Stuff::Knot | Stuff::Burl);
    let mut burl = false;
    let whole = union(features, p, f, f, lump, |s| burl |= s == Stuff::Burl);
    let far = crate::field::FAR;
    let most = MELT + EDGE - whole;
    let hole = union(features, p, far, most, |s| s == Stuff::Hole, |_| ());
    let cut = -smin(-whole, hole, EDGE);
    let most = MELT + cut + RUN;
    let resin = union(features, p, far, most, |s| s == Stuff::Resin, |_| ());
    Shaped {
        f: smin(cut, resin, RUN),
        whole,
        burl: burl && whole < 0.0,
        // on its own surface it is 0, give or take: only the wood tells which it is
        resin: resin - cut,
    }
}

/// The least and the most that the ground can be away within `radius` of `p`, where the
/// branches alone are between `lo` and `hi`.
pub fn bounds(features: &[Feature], p: &V4, radius: f64, (lo, hi): (f64, f64)) -> (f64, f64) {
    let far = crate::field::FAR;
    let (mut whole, mut hole, mut resin) = ((lo, hi), (far, far), (far, far));
    // none that is farther than this comes near enough to change anything
    let most = cosh_sinh(2.0 * radius + lo.abs().max(hi.abs()) + MELT + EDGE + RUN);
    for x in features.iter().filter(|x| !x.beyond(p, most)) {
        let (g, slack) = (x.sdf(p), radius * x.steep());
        let sum = match x.stuff {
            Stuff::Knot | Stuff::Burl => &mut whole,
            Stuff::Hole => &mut hole,
            Stuff::Resin => &mut resin,
        };
        *sum = (smin(sum.0, g - slack, x.melt), sum.1.min(g + slack));
        // rounding only ever takes away from it
    }
    let cut = (whole.0.max(-hole.1), -smin(-whole.1, hole.0, EDGE));
    (smin(cut.0, resin.0, RUN), cut.1.min(resin.1))
}

/// Those that matter within `reach` of `p`.
pub fn near(features: &[Feature], p: &V4, reach: f64) -> Vec<Feature> {
    let within = cosh_sinh(reach + MELT);
    let here = |x: &&Feature| !x.beyond(p, within) && x.sdf(p) < reach + x.melt.max(EDGE);
    features.iter().filter(here).copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    fn some_point(dice: &mut Rng, near: &V4, far: f64) -> V4 {
        let v = [0, 1, 2, 3].map(|_| dice.next() - 0.5);
        exp_map(near, &snorm(&tangent_at(near, &v)), far * dice.next())
    }

    /// A ring is as far away as the nearest of many balls along it.
    #[test]
    fn a_ring_is_where_it_should_be() {
        let mut dice = Rng::new(5);
        let c = to_h(0.3, 0.6, 1.2);
        let [out, u, v] = complete_basis(&c, &[]);
        let ring = Feature::ring(Stuff::Knot, c, out, 0.3, 0.05, 0.01);
        for _ in 0..200 {
            let p = some_point(&mut dice, &c, 0.8);
            let on = (0..4000).map(|i| {
                let th = std::f64::consts::TAU * i as f64 / 4000.0;
                hdist(&p, &exp_map(&c, &lin(&u, th.cos(), &v, th.sin()), 0.3))
            });
            let want = on.fold(f64::MAX, f64::min) - 0.05;
            assert!((ring.sdf(&p) - want).abs() < 1e-5);
        }
    }

    /// Leaving out what is too far away to matter changes nothing.
    #[test]
    fn what_is_far_away_does_not_matter() {
        let mut dice = Rng::new(3);
        let c = to_h(0.3, 0.6, 1.2);
        let n = complete_basis(&c, &[])[1];
        let mut held = 0;
        for _ in 0..300 {
            let mut some = |stuff| {
                let (a, b) = (
                    some_point(&mut dice, &c, 0.3),
                    some_point(&mut dice, &c, 0.3),
                );
                Feature::rod(stuff, a, b, [0.02, 0.03], 0.01)
            };
            let [lump, hole, resin] = [Stuff::Burl, Stuff::Hole, Stuff::Resin].map(&mut some);
            for _ in 0..20 {
                let p = some_point(&mut dice, &c, 0.4);
                let f = mdot(&p, &n).asinh();
                let whole = smin(f, lump.sdf(&p), 0.01);
                let cut = -smin(-whole, hole.sdf(&p), EDGE);
                let want = smin(cut, resin.sdf(&p), RUN);
                let got = shape(&[resin, hole, lump], &p, f);
                assert!((got.f - want).abs() < 1e-9, "{} is not {want}", got.f);
                assert_eq!(got.whole, whole);
                held += (want != f) as usize;
            }
        }
        assert!(held > 500, "{held}");
    }

    /// Nothing within a ball is outside the bounds for it, whatever is around.
    #[test]
    fn bounds_hold() {
        let mut dice = Rng::new(9);
        for _ in 0..400 {
            let c = to_h(0.3, 0.6, 1.2);
            let all: Vec<Feature> = (0..5)
                .map(|i| {
                    let (a, b) = (
                        some_point(&mut dice, &c, 0.1),
                        some_point(&mut dice, &c, 0.1),
                    );
                    let stuff = [Stuff::Knot, Stuff::Burl, Stuff::Hole, Stuff::Resin][i % 4];
                    let r = [dice.range(0.01, 0.04), dice.range(0.01, 0.04)];
                    let melt = dice.range(0.001, 0.02);
                    match dice.next() < 0.3 {
                        true => Feature::ring(stuff, a, toward(&a, &b), 0.03, r[0], melt),
                        false => Feature::rod(stuff, a, b, r, melt),
                    }
                })
                .collect();
            // the branch is a half-space
            let n = complete_basis(&c, &[])[1];
            let flat = |p: &V4| mdot(p, &n).asinh();
            let (p, radius) = (some_point(&mut dice, &c, 0.15), dice.range(0.0, 0.05));
            let (lo, hi) = bounds(&all, &p, radius, (flat(&p) - radius, flat(&p) + radius));
            for _ in 0..20 {
                let q = some_point(&mut dice, &p, radius);
                let f = shape(&all, &q, flat(&q)).f;
                assert!(lo - 1e-9 <= f && f <= hi + 1e-9, "{f} outside {lo}..{hi}");
            }
        }
    }
}
