//! The light of a tree's fruits, worked out once for each vertex when a mesh is made.
//!
//! * **A tree is lit by its own fruits only.** Those of others add 3 % on average. So all
//!   meshes of a tree agree, whatever else happens to be loaded: no edge shows between two
//!   chunks, two levels of detail or two cells.
//! * **Four numbers**: the sum over the fruits of direction times strength, and the sum of
//!   the strengths. The first gives every bump its light side; the second is what comes
//!   round corners.
//! * **Few fruits or none** have the trees of version 1 and the test worlds. There the light
//!   from infinity they grow toward is worked in the same way, or they would be black.

use crate::fruits::MANGO_AS_BALL;
use crate::lorentz::*;
use crate::mesh::MeshData;
use crate::mushrooms::Cluster;
use crate::solid::{Ball, BallKind};

/// How far (R) a fruit's light goes.
pub const SIGHT: f64 = 1.5;
/// How far (R) the light of a mushroom goes.
pub const GLOW_SIGHT: f64 = 0.04;
/// How bright one is next to a fruit.
const GLOW: f64 = 2.0;
/// How bright the light from infinity is where there are too few fruits.
pub const MOON: f64 = 0.3;
/// The even light on trees so far away that nobody knows their fruits: about what those
/// give on average.
const FAR_OFF: f64 = 0.25;
/// So many vertices in a row look for the fruits near them together.
const RUN: usize = 128;

/// What shines on a tree, in the chart of its slot.
#[derive(Clone, Debug, Default)]
pub struct Shine {
    fruits: Vec<Lamp>,
    /// The light from infinity.
    moon: f64,
    /// Light from all sides.
    even: f64,
    /// A ball around the fruits.
    around: Option<(V4, f64)>,
    /// Mushrooms. They shine only where the sky doesn't.
    pub glow: Vec<Cluster>,
}

/// Where a fruit is, and 1 / (3 r)², which says how fast its light fades.
#[derive(Clone, Copy, Debug)]
struct Lamp {
    at: V4,
    fade: f64,
    /// How bright it is, next to a ripe fruit.
    power: f64,
}

/// How bright fruits are that aren't ripe.
const UNRIPE: f64 = 0.25;

/// The direction times strength of all light at a point, and the sum of the strengths.
pub type Light = (V4, f64);

impl Shine {
    pub fn of<'a>(balls: impl IntoIterator<Item = &'a Ball>, moon: f64) -> Shine {
        let lamp = |b: &Ball| {
            let (r, power) = match b.kind {
                BallKind::Fruit => (b.r, 1.0),
                BallKind::Mango => (MANGO_AS_BALL * b.r, 1.0),
                BallKind::Unripe => (MANGO_AS_BALL * b.r, UNRIPE),
                // drawn at half its size
                BallKind::Spore => (0.5 * b.r, 1.0),
                _ => return None,
            };
            let fade = 1.0 / (9.0 * r * r);
            Some(Lamp {
                at: b.c,
                fade,
                power,
            })
        };
        let fruits: Vec<Lamp> = balls.into_iter().filter_map(lamp).collect();
        let around = fruits.first().map(|first| {
            let far = |f: &Lamp| hdist(&f.at, &first.at);
            (first.at, fruits.iter().map(far).fold(0.0, f64::max))
        });
        Shine {
            fruits,
            moon,
            even: 0.0,
            around,
            glow: vec![],
        }
    }

    pub fn and_glow(self, glow: Vec<Cluster>) -> Shine {
        Shine { glow, ..self }
    }

    /// For a tree whose fruits nobody knows.
    pub fn unknown(moon: f64) -> Shine {
        Shine {
            moon,
            even: if moon > 0.0 { 0.0 } else { FAR_OFF },
            ..Default::default()
        }
    }

    /// Where its ripe fruits are and how large.
    pub fn fruits(&self) -> impl Iterator<Item = (V4, f64)> + '_ {
        self.fruits
            .iter()
            .filter(|f| f.power == 1.0)
            .map(|f| (f.at, 1.0 / (3.0 * f.fade.sqrt())))
    }

    /// Whether some of it reaches `p`, a point of the slot's chart.
    pub fn reaches(&self, p: &V4) -> bool {
        let there = |(c, r): (V4, f64)| hdist(&c, p) < r + SIGHT;
        self.around.map_or(self.moon > 0.0, there)
    }

    pub fn has_moon(&self) -> bool {
        self.moon > 0.0
    }

    /// The same in the chart `map` leads to.
    pub fn moved(&self, map: &M4) -> Shine {
        let there = |f: &Lamp| Lamp {
            at: map.apply(&f.at),
            ..*f
        };
        Shine {
            fruits: self.fruits.iter().map(there).collect(),
            around: self.around.map(|(c, r)| (map.apply(&c), r)),
            glow: self.glow.iter().map(|c| c.transformed(map)).collect(),
            ..*self
        }
    }

    /// What of it can matter within `wide` of `mid`.
    pub fn near(&self, mid: &V4, wide: f64) -> Shine {
        let reach = (SIGHT + wide).cosh();
        let near = |f: &&Lamp| -mdot(&f.at, mid) < reach;
        Shine {
            fruits: self.fruits.iter().filter(near).cloned().collect(),
            glow: self.glow_near(mid, wide).copied().collect(),
            ..*self
        }
    }

    /// The light at `p`.
    pub fn at(&self, p: &V4) -> Light {
        let (v, all) = self.fruits_at(p);
        if self.moon == 0.0 {
            return (v, all);
        }
        (lin(&v, 1.0, &toward(p, &LIGHT), self.moon), all + self.moon)
    }

    /// The light of the fruits alone.
    pub fn fruits_at(&self, p: &V4) -> Light {
        shining(p, SIGHT, self.even, self.fruits.iter().copied())
    }

    /// Mushrooms whose light comes within `wide` of `mid`.
    pub fn glow_near(&self, mid: &V4, wide: f64) -> impl Iterator<Item = &Cluster> {
        let reach = (GLOW_SIGHT + wide).cosh();
        let mid = *mid;
        self.glow.iter().filter(move |c| -mdot(&c.at, &mid) < reach)
    }

    /// The light of the mushrooms.
    pub fn glow_at(&self, p: &V4) -> Light {
        let lamp = |c: &Cluster| Lamp {
            // a little above the ground, or that would get none
            at: exp_map(&c.at, &c.up, 2.0 * c.r),
            fade: 1.0 / (49.0 * c.r * c.r),
            power: 1.0,
        };
        let (v, all) = shining(p, GLOW_SIGHT, 0.0, self.glow.iter().map(lamp));
        (scale(&v, GLOW), all * GLOW)
    }

    /// The light at `p`, which is so `open` to the sky: 1 outside, 0 deep in the wood. The
    /// deeper, the less comes from outside, and the more from what glows in there: so no
    /// mushroom shines through the bark.
    pub fn in_the_open(&self, p: &V4, open: f64) -> Light {
        let (v, all) = self.at(p);
        if open >= 1.0 || self.glow.is_empty() {
            return (scale(&v, open), all * open);
        }
        let (u, more) = self.glow_at(p);
        let shut = 1.0 - open;
        (lin(&v, open, &u, shut), all * open + more * shut)
    }

    /// Light the vertices of `m` from `first` on. `map` takes the slot's chart to the
    /// mesh's.
    pub fn light(&self, m: &mut MeshData, map: &M4, first: usize) {
        let exact = |p: &[f32; 4]| hnorm(&p.map(|x| x as f64));
        let here = self.moved(map);
        m.lit.resize(first, [0.0; 4]);
        for run in m.pos[first..].chunks(RUN) {
            let at: Vec<V4> = run.iter().map(exact).collect();
            let far = at.iter().map(|p| -mdot(p, &at[0])).fold(1.0, f64::max);
            let near = here.near(&at[0], far.acosh());
            m.lit.extend(at.iter().map(|p| packed(&near.at(p))));
        }
    }
}

/// The light of `lamps` that shine no farther than `sight`, and `even` light besides.
fn shining(p: &V4, sight: f64, even: f64, lamps: impl Iterator<Item = Lamp>) -> Light {
    let farthest = sight.cosh();
    let (mut v, mut all) = ([0.0; 4], even);
    // how much of `p` itself is in the sum, to be taken out in the end
    let mut own = 0.0;
    for f in lamps {
        let ch = -mdot(p, &f.at);
        if ch >= farthest {
            continue;
        }
        // spheres in H³ grow by sinh²
        let sh2 = (ch * ch - 1.0).max(0.0);
        let u = (ch - 1.0).max(0.0) / (farthest - 1.0);
        let fade = 1.0 - u * u;
        let e = f.power * fade * fade / ((1.0 + f.fade * sh2) * ch.max(1.0).sqrt());
        let k = e / sh2.max(1e-12).sqrt();
        for (v, f) in v.iter_mut().zip(&f.at) {
            *v += k * f;
        }
        own += k * ch;
        all += e;
    }
    (lin(&v, 1.0, p, -own), all)
}

/// As a vertex keeps it. The direction's last number is left out: it is tangent to the
/// vertex, which says what it was.
pub fn packed((v, all): &Light) -> [f32; 4] {
    [v[0], v[1], v[2], *all].map(|x| x as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::WorldParams;
    use crate::solid::spawn_slot;
    use crate::tiling::*;
    use crate::tree::generate;

    fn fruit(c: V4, r: f64) -> Ball {
        Ball {
            c,
            r,
            kind: BallKind::Fruit,
            hue: 0.5,
            way: [0.0; 4],
        }
    }

    #[test]
    fn light_comes_from_the_fruit() {
        let r = 0.01;
        let to = snorm(&toward(&ORIGIN, &to_h(0.4, 0.2, 1.1)));
        let mut last = f64::INFINITY;
        for d in [0.012, 0.05, 0.2, 0.7, 1.4] {
            let s = Shine::of(&[fruit(exp_map(&ORIGIN, &to, d), r)], 0.0);
            let (v, all) = s.at(&ORIGIN);
            assert!(all > 0.0 && all < last, "{all} at {d}");
            last = all;
            // one fruit: all of its light comes from there
            let off = lin(&v, 1.0, &to, -all);
            assert!(off.iter().all(|x| x.abs() < 1e-6 * all), "{v:?}");
        }
        let s = Shine::of(&[fruit(exp_map(&ORIGIN, &to, SIGHT), r)], 0.0);
        assert!(s.at(&ORIGIN).1 < 1e-9, "it ends without an edge");
    }

    /// One place looks the same in every chart, alone or as one of many vertices.
    #[test]
    fn every_mesh_agrees() {
        let t = generate(&WorldParams::default(), spawn_slot());
        let shine = Shine::of(&t.balls, 0.0);
        let mut rng = h3_space::rng::Rng::new(5);
        let mut lit = 0;
        for i in 0..40 {
            let cap = &t.caps[(rng.next() * t.caps.len() as f64) as usize];
            let (cell, map) = locate(t.slot, &cap.a);
            let mut m = MeshData::default();
            let first = i % 3;
            let near = |rng: &mut h3_space::rng::Rng| {
                let u = snorm(&tangent_at(
                    &cap.a,
                    &[rng.next(), rng.next(), rng.next(), 0.0],
                ));
                exp_map(&cap.a, &u, 0.3 * rng.next())
            };
            let points: Vec<V4> = (0..300).map(|_| near(&mut rng)).collect();
            for p in &points {
                let p = map.apply(p);
                m.vert(&p, &snorm(&toward(&p, &LIGHT)), [1.0; 3], [0.0; 3]);
            }
            shine.light(&mut m, &map, first);
            assert_eq!(m.lit.len(), m.pos.len(), "{cell:?}");
            for (p, l) in points.iter().zip(&m.lit).skip(first) {
                let (v, all) = shine.at(p);
                let want = packed(&(map.apply(&v), all));
                for (a, b) in want.iter().zip(l) {
                    assert!((a - b).abs() < 1e-3 * (1.0 + a.abs()), "{want:?} {l:?}");
                }
                lit += (all > 0.05) as usize;
            }
        }
        assert!(lit > 3000, "only {lit} of 12000 see a fruit");
    }

    /// A tree seen from far away has the light it has close up (chunks: see
    /// `undug_ground_shows_no_wood`). A tree whose fruits nobody knows has an even one.
    #[test]
    fn a_far_tree_keeps_its_light() {
        let params = WorldParams::default();
        let t = generate(&params, spawn_slot());
        let map = chart_map(t.slot, t.slot.offset(1, 0));
        let v = crate::lod::Viewer {
            at: exp_map(&t.caps[0].a, &t.caps[0].n0, 2.5),
            detail: params.detail,
            sight: params.sight(),
            margin: 0.1,
        };
        let mut m = MeshData::default();
        // something that is lit already stays as it is
        m.vert(&ORIGIN, &[1.0, 0.0, 0.0, 0.0], [1.0; 3], [0.0; 3]);
        m.lit.push([9.0; 4]);
        crate::lod::far_solid(&mut m, &map, &t, &v);
        let n = [m.pos.len(), m.lit.len()];
        assert!(n[0] > 1000 && n[0] == n[1], "{n:?}");
        assert_eq!(m.lit[0], [9.0; 4]);
        for i in (1..m.pos.len()).step_by(17) {
            // a fruit glows, whatever shines on it
            if m.ex[i][2] > 0.75 {
                continue;
            }
            let (p, lit) = (&m.pos[i], &m.lit[i]);
            let p = map.linv().apply(&hnorm(&p.map(|x| x as f64)));
            let (v, all) = t.shine.at(&p);
            for (a, b) in packed(&(map.apply(&v), all)).iter().zip(lit) {
                assert!((a - b).abs() < 5e-3 * (1.0 + a.abs()), "{a} {b}");
            }
        }
    }

    #[test]
    fn where_there_are_no_fruits_the_light_comes_from_infinity() {
        let s = Shine::of(&[], MOON);
        for p in [ORIGIN, to_h(0.3, -0.7, 0.2)] {
            let (v, all) = s.at(&p);
            let off = lin(&v, 1.0, &toward(&p, &LIGHT), -MOON);
            assert!(off.iter().all(|x| x.abs() < 1e-9) && all == MOON);
        }
    }
}
