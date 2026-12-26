//! The pattern of bark, in the coordinates of its own branch: how far along it and which
//! way around it, so it follows every branch. The tube shader (hyper.gdshader) draws the
//! same pattern; the voxels have it as relief, and in their colors.

use crate::solid::Grain;
use std::f64::consts::TAU;

/// Around a branch, so many ridges of each size; how deep the cracks between them are,
/// next to their width; and how much darker a crack is than a ridge. The smallest are as
/// wide as a creature on a trunk: were they deeper, it couldn't walk there without halts.
const SIZES: [(f64, f64, f64); 4] = [
    (10.0, 0.05, 0.25),
    (34.0, 0.075, 0.4),
    (118.0, 0.08, 0.45),
    (410.0, 0.06, 0.45),
];
/// Ridges fade out as they get narrower, from the second width to the first (R).
const WIDTH: (f64, f64) = (0.0015, 0.004);
/// How much of the height of a ridge lies outside the round shape of its branch. The rest
/// goes in.
const OUT: f64 = 0.3;
/// How far from the surface (radii) the relief goes on: the two larger sizes, and the
/// smaller ones. Twice as far, it is gone. Nobody sees it there, and it takes long.
const REACH: [f64; 4] = [0.08, 0.08, 0.02, 0.02];
/// How dark the bark is on average, next to one without cracks.
const SHADE: f64 = 0.187;

/// How far the relief goes out from the round shape of a branch at most, and how far in,
/// over its radius.
pub fn most(grain: &Grain) -> (f64, f64) {
    if grain.ridges {
        let deep = SIZES.map(|s| TAU * s.1 / s.0);
        // the largest cracks have none of the others in them
        (OUT * deep.iter().sum::<f64>(), (1.0 - OUT) * deep[0])
    } else {
        (0.015, 0.015)
    }
}

/// Relief as a fraction of the radius `r`, where the round shape is `off` radii away:
/// `a` radii of the thickest part along the branch and `th` around it.
#[inline]
pub fn relief(grain: &Grain, a: f64, th: f64, r: f64, off: f64) -> f64 {
    if !grain.ridges {
        return plates(1.5 * a, th);
    }
    let mut h = 0.0;
    // small ridges end where a larger crack begins: cracks of all sizes in one place would
    // be too steep to climb out of
    let mut on_top = 1.0;
    let seen = |i: usize| (2.0 - off.abs() / REACH[i]).clamp(0.0, 1.0) * wide_enough(i, r);
    ridges(a, th, seen, |i, shown, x| {
        let (n, deep, _) = SIZES[i];
        // cracks as sharp as they are drawn would stop small creatures on a trunk
        let ridge = 1.0 - (1.0 - x).powi(3);
        h += on_top * shown * deep * TAU / n * (ridge - (1.0 - OUT));
        on_top *= (3.0 * x).min(1.0);
    });
    h
}

/// How light ridged bark is there, to someone who sees nothing smaller than `finest` (R).
pub fn light(a: f64, th: f64, r: f64, finest: f64) -> f32 {
    let mut light = 1.0;
    let seen = |i: usize| (0.5 * width(i, r) / finest - 1.0).clamp(0.0, 1.0) * wide_enough(i, r);
    let mut left = [true; 4];
    ridges(a, th, seen, |i, shown, x| {
        let crack = (1.0 - x).powi(5);
        light *= 1.0 - SIZES[i].2 * (SHADE + (crack - SHADE) * shown);
        left[i] = false;
    });
    for (s, _) in SIZES.iter().zip(left).filter(|s| s.1) {
        light *= 1.0 - s.2 * SHADE;
    }
    (0.45 + 0.75 * light) as f32
}

/// Around a branch, so many patches of moss and lichen of each size, and how much each
/// counts. They fade out like ridges as they get narrower, but later.
const PATCHES: [(f64, f64); 5] = [
    (3.0, 0.45),
    (11.0, 0.4),
    (37.0, 0.35),
    (129.0, 0.35),
    (451.0, 0.35),
];
const PATCH_WIDTH: (f64, f64) = (0.0012, 0.002);

/// What grows on ridged bark, to someone who sees nothing smaller than `finest` (R): moss
/// where it is high, lichen where it is low, once the light has had its say (see `grown`
/// in hyper.gdshader, which draws the same on tubes).
pub fn patches(a: f64, th: f64, r: f64, finest: f64) -> f32 {
    let mut sum = 0.0;
    for (i, (n, high)) in PATCHES.into_iter().enumerate() {
        let wide = TAU * r / n;
        let shown = (0.25 * wide / finest - 1.0).clamp(0.0, 1.0)
            * ((wide - PATCH_WIDTH.0) / (PATCH_WIDTH.1 - PATCH_WIDTH.0)).clamp(0.0, 1.0);
        let (l, half) = (a * n, (0.5 * n).floor());
        let one = (n * th + 1.9 * (0.35 * l + i as f64).sin()).sin();
        let two = (0.6 * l + 1.7 * (half * th + 2.0 * i as f64).sin()).sin();
        sum += high * shown * one * two;
    }
    sum as f32
}

fn width(i: usize, r: f64) -> f64 {
    TAU * r / SIZES[i].0
}
fn wide_enough(i: usize, r: f64) -> f64 {
    ((width(i, r) - WIDTH.0) / (WIDTH.1 - WIDTH.0)).clamp(0.0, 1.0)
}

/// Long ridges along the branch, parted by cracks that run together and apart. For each
/// size that is `seen` at all, calls `add` with how much of it shows and how far from a
/// crack this is: 0 in it, 1 in the middle of a ridge.
#[inline]
fn ridges(a: f64, th: f64, seen: impl Fn(usize) -> f64, mut add: impl FnMut(usize, f64, f64)) {
    let mut turn = 0.0;
    let sway = 3.0 * th.sin();
    for (i, (n, _, _)) in SIZES.into_iter().enumerate() {
        let shown = seen(i);
        if shown == 0.0 {
            break; // smaller ones aren't seen either
        }
        // two families of cracks, leaning a little to either side: long lozenges
        let lean = a * n / 13.0;
        let w = 0.9 * (0.7 * lean + sway + i as f64).sin();
        let x = 0.5 * n * th + turn;
        let one = (x + lean + w).sin().abs();
        let two = (x - 0.8 * lean + 1.3 * w + 1.0).sin().abs();
        add(i, shown, one.min(two));
        // the cracks of a smaller size turn aside with those of the larger ones
        turn += 0.6 * one;
    }
}

/// The bark of version 1 and of the test worlds: plates and cracks.
#[inline]
fn plates(a: f64, th: f64) -> f64 {
    let plates = (a * 2.1 + 2.4 * (th * 7.0 + a * 0.6).sin()).sin()
        * (th * 13.0 + 1.7 * (a * 1.3).sin()).sin();
    let fine = (a * 11.0 + th * 3.0).sin() * (th * 41.0 + a * 2.0).sin();
    0.012 * plates.clamp(-0.6, 0.6) / 0.6 + 0.003 * fine
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    const NEW: Grain = Grain {
        ridges: true,
        ..Grain::plates(1.0)
    };

    /// Points all over a branch of radius `r`.
    fn all_over() -> impl Iterator<Item = (f64, f64)> {
        (0..200).flat_map(|i| (0..500).map(move |j| (0.031 * i as f64, TAU * j as f64 / 500.0)))
    }

    #[test]
    fn relief_stays_within_its_bounds_and_uses_them() {
        for grain in [Grain::plates(1.0), NEW] {
            for r in [0.01, 0.05, 0.22] {
                let all = all_over().map(|(a, th)| relief(&grain, a, th, r, 0.0));
                let got = all.fold((0.0, 0.0), |m: (f64, f64), h| (m.0.max(h), m.1.max(-h)));
                let most = most(&grain);
                assert!(got.0 <= most.0 && got.1 <= most.1, "{got:?} at {r}");
                let all = got.0 > 0.6 * most.0 && got.1 > 0.6 * most.1;
                assert!(r < 0.2 || all, "only {got:?} at {r}");
            }
        }
    }

    /// Cracks of several sizes in one place don't add up to walls that stop a creature.
    #[test]
    fn bark_is_not_too_steep_to_walk_on() {
        const E: f64 = 1e-5;
        let steep = |(a, th): (f64, f64)| {
            let h = |a, th| relief(&NEW, a, th, 0.29, 0.0);
            let along = h(a + E, th) - h(a, th);
            let around = h(a, th + E) - h(a, th);
            along.hypot(around) / E
        };
        let mut all: Vec<f64> = all_over().map(steep).collect();
        all.sort_by(f64::total_cmp);
        let share = |x: f64| all[(x * all.len() as f64) as usize].atan().to_degrees();
        assert!(
            share(0.99) < 50.0,
            "one in a hundred: {} degrees",
            share(0.99)
        );
        assert!(
            share(0.9999) < 62.0,
            "the steepest: {} degrees",
            share(0.9999)
        );
    }

    /// Moss and lichen have room, everywhere and on limbs of any width.
    #[test]
    fn patches_have_no_seam_and_vary() {
        for (a, _) in all_over() {
            let [x, y] = [PI, -PI].map(|th| patches(a, th, 0.22, 1e-4));
            assert!((x - y).abs() < 1e-6, "{x} and {y} at {a}");
        }
        for r in [0.02, 0.08, 0.29] {
            let all: Vec<f32> = all_over().map(|(a, th)| patches(a, th, r, 1e-4)).collect();
            let share = |f: fn(f32) -> bool| {
                all.iter().filter(|x| f(**x)).count() as f64 / all.len() as f64
            };
            let (high, low) = (share(|x| x > 0.25), share(|x| x < -0.25));
            assert!((0.12..0.4).contains(&high), "{high} at {r}");
            assert!((0.12..0.4).contains(&low), "{low} at {r}");
        }
    }

    #[test]
    fn the_pattern_has_no_seam() {
        for (a, _) in all_over() {
            let [x, y] = [PI, -PI].map(|th| relief(&NEW, a, th, 0.22, 0.0));
            assert!((x - y).abs() < 1e-9, "{x} and {y} at {a}");
        }
    }

    /// Ridges run along the branch: the relief changes much faster around it.
    #[test]
    fn ridges_run_along_the_branch() {
        let r = 0.22;
        let (mut along, mut around) = (0.0, 0.0);
        for (a, th) in all_over() {
            let h = |a, th| relief(&NEW, a, th, r, 0.0);
            along += (h(a + 1e-4, th) - h(a, th)).abs();
            around += (h(a, th + 1e-4) - h(a, th)).abs();
        }
        assert!(around > 3.0 * along, "{around} around, {along} along");
    }

    /// Whether cracks are drawn or too small for it, bark is as dark on average.
    #[test]
    fn far_bark_is_as_dark_as_near_bark() {
        let mean = |finest: f64| {
            let all = all_over().map(|(a, th)| light(a, th, 0.22, finest) as f64);
            all.sum::<f64>() / 1e5
        };
        let (near, far) = (mean(1e-5), mean(1.0));
        assert!((near - far).abs() < 0.02, "{near} near, {far} far");
    }
}
