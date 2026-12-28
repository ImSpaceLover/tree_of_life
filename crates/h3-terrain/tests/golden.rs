//! Fingerprints of the generator for fixed seeds. If this fails, generation changed:
//! if that was intended, add a new generator version instead of editing the old one.
use h3_terrain::field::FieldIndex;
use h3_terrain::lorentz::*;
use h3_terrain::params::WorldParams;
use h3_terrain::solid::{spawn_slot, BallKind, Solid};
use h3_terrain::testworld::TestWorld;
use h3_terrain::tiling::Cell;
use h3_terrain::tree::{build, generate, v1, v2, v3, Growth};
use std::collections::HashMap;
use std::sync::Arc;

fn fnv(h: &mut u64, x: f64) {
    // 1e-6 R ≈ 1 mm: robust to last-bit libm differences between platforms
    let q = (x * 1e6).round() as i64;
    for b in q.to_le_bytes() {
        *h ^= b as u64;
        *h = h.wrapping_mul(0x100000001b3);
    }
}

fn fingerprint(seed: u32) -> (u64, u64) {
    let params = WorldParams {
        seed,
        ..WorldParams::default()
    };
    let slot = spawn_slot();
    let solid: Solid = build(slot, v1::grow(params.seed, &params.rules, slot));
    let mut hs = 0xcbf29ce484222325u64;
    for c in &solid.caps {
        for x in c.a.iter().chain(c.b.iter()) {
            fnv(&mut hs, *x);
        }
        fnv(&mut hs, c.r0);
        fnv(&mut hs, c.r1);
    }
    let mut index = FieldIndex::new();
    index.add_solid(&solid);
    let mut solids = HashMap::new();
    solids.insert(slot, Arc::new(solid.clone()));
    let mut hf = 0xcbf29ce484222325u64;
    for c in solid.caps.iter().take(64) {
        let up = toward(&c.a, &c.b);
        // a direction at `a` perpendicular to the chain, 1.5 radii out
        let side = snorm(&orth_to(&tangent_at(&c.a, &[0.0, 0.0, 1.0, 0.0]), &up));
        if side == [0.0; 4] || mdot(&side, &side) < 1e-6 {
            continue;
        }
        let p = exp_map(&c.a, &side, c.r0 * 1.5);
        fnv(&mut hf, index.eval(&solids, slot, &p));
    }
    (hs, hf)
}

#[test]
fn generator_v1_fingerprints() {
    let got: Vec<(u64, u64)> = [7u32, 1, 12345].iter().map(|&s| fingerprint(s)).collect();
    println!("{got:?}");
    let want: Vec<(u64, u64)> = vec![
        (15686407690494807652, 6052085234810469879),
        (107065016917627253, 6369953914575430768),
        (1496112223179048910, 13072704671531092513),
    ];
    assert_eq!(got, want);
}

const START: u64 = 0xcbf29ce484222325;

/// Which slots have a tree, and where it is rooted: all that decides which trees there
/// are. Slots around the start, in its layer and those above and below.
fn roots(params: &WorldParams) -> (usize, u64) {
    let (mut trees, mut h) = (0, START);
    let home = spawn_slot();
    for k in -2..=2 {
        for i in -12..=12 {
            for j in -12..=12 {
                let mut slot = home.offset(i, j);
                slot.k += 7 * k;
                let first = v1::Seed::of(params.seed, slot);
                let (root, exists) = (first.root(), first.grows(&params.rules));
                trees += exists as usize;
                fnv(&mut h, exists as u8 as f64);
                for x in root {
                    // a root high up has large coordinates: their last digits differ
                    fnv(&mut h, x * 1e-2);
                }
            }
        }
    }
    (trees, h)
}

/// The rest of what a tree is: tint, leaves, spores, and how its limbs hang together.
fn looks(params: &WorldParams) -> (usize, u64) {
    let (mut leaves, mut h) = (0, START);
    for (a, b) in [(0, 0), (1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (2, -1)] {
        let slot = spawn_slot().offset(a, b);
        let t = build(slot, v1::grow(params.seed, &params.rules, slot));
        fnv(&mut h, t.grain.tint);
        fnv(&mut h, t.chains.len() as f64);
        for c in &t.chains {
            fnv(&mut h, c.pts.len() as f64);
        }
        for ball in &t.balls {
            leaves += 1;
            for x in ball.c {
                fnv(&mut h, x * 1e-2);
            }
            fnv(&mut h, ball.r * 1e-2);
            fnv(&mut h, ball.hue * 1e-2);
            fnv(&mut h, (ball.kind == BallKind::Spore) as u8 as f64);
        }
    }
    (leaves, h)
}

#[test]
fn generator_v1_roots_and_looks() {
    let plain = WorldParams::default();
    // the four numbers a save keeps, all moved
    let mut other = WorldParams {
        seed: 99,
        ..WorldParams::default()
    };
    other.rules.girth = 0.15;
    other.rules.branching = 0.4;
    other.rules.foliage = 0.3;
    other.rules.density = 0.35;
    let got: Vec<_> = [&plain, &other].map(|p| (roots(p), looks(p))).to_vec();
    println!("{got:?}");
    let want = vec![
        ((1888, 6304312133477847545), (512, 7141788528400157800)),
        ((1088, 4268847297109413480), (57, 1956116852858440712)),
    ];
    assert_eq!(got, want);
}

/// Every number of a tree, to the last bit.
fn exact(g: &Growth) -> u64 {
    let mut h = START;
    let mut add = |x: f64| {
        for b in x.to_bits().to_le_bytes() {
            h = (h ^ b as u64).wrapping_mul(0x100000001b3);
        }
    };
    [g.grain.tint, g.grain.gold, g.grain.heart, g.grain.resin]
        .into_iter()
        .for_each(&mut add);
    g.root.into_iter().for_each(&mut add);
    for (pts, rs) in &g.limbs {
        add(pts.len() as f64);
        pts.iter().flatten().chain(rs).for_each(|x| add(*x));
    }
    for b in &g.balls {
        b.c.into_iter().for_each(&mut add);
        [b.r, b.hue, b.kind as u8 as f64]
            .into_iter()
            .for_each(&mut add);
    }
    for f in &g.features {
        f.numbers().iter().for_each(|x| add(*x));
    }
    h
}

type Exact = (&'static str, usize, usize, usize, u64);

/// The trees nearest to the start of every kind, with two seeds. `tree` says the kind of a
/// slot's tree and grows it, if it has one.
fn of_every_kind(
    tree: impl Fn(u32, Cell) -> Option<(&'static str, Box<dyn Fn() -> Growth>)>,
) -> Vec<Exact> {
    let mut got = vec![];
    for seed in [7, 12345] {
        let mut kinds: Vec<&str> = vec![];
        for i in 0..40_000 {
            let (a, b) = (i % 200, i / 200);
            // from the start outward: 0, 1, -1, 2, -2, ...
            let out = |n: i64| if n % 2 == 0 { -n / 2 } else { n / 2 + 1 };
            let slot = spawn_slot().offset(out(a), out(b));
            let Some((kind, grow)) = tree(seed, slot).filter(|t| !kinds.contains(&t.0)) else {
                continue;
            };
            kinds.push(kind);
            let g = grow();
            got.push((
                kind,
                g.limbs.len(),
                g.balls.len(),
                g.features.len(),
                exact(&g),
            ));
        }
        assert_eq!(kinds.len(), 4, "{kinds:?}");
    }
    got
}

/// Trees of version 2 are the same to the last bit on every computer.
#[test]
fn generator_v2_is_exact() {
    let rules = WorldParams::default().rules;
    let got = of_every_kind(|seed, slot| {
        let grows = v2::grows(&rules, &v1::Seed::of(seed, slot));
        let grow = move || v2::grow(seed, &WorldParams::default().rules, slot);
        grows.then(|| (v2::kind_of(seed, slot).name, Box::new(grow) as _))
    });
    let want = [
        ("forest", 7153, 16792, 9616, 12492924378122735532),
        ("old growth", 2452, 6219, 5060, 17663008808640220944),
        ("thicket", 4489, 8119, 904, 3902813740582098927),
        ("amber wood", 3817, 11550, 8789, 2618530724658331935),
        ("forest", 9085, 20365, 10603, 4342945272483455600),
        ("old growth", 2781, 7054, 6164, 16078190922435904285),
        ("amber wood", 5889, 16089, 11164, 18424016359827357428),
        ("thicket", 5127, 9445, 1020, 15983384237857724527),
    ];
    assert_eq!(got, want);
}

/// And so are those of version 3, which also say which way their fruits hang.
#[test]
fn generator_v3_is_exact() {
    let rules = WorldParams::default().rules;
    let got = of_every_kind(|seed, slot| {
        let grow = move || {
            let mut g = v3::grow(seed, &WorldParams::default().rules, slot);
            g.root = g.balls.iter().fold(g.root, |a, b| add(&a, &b.way));
            g
        };
        let grows = v3::grows(seed, &rules, slot);
        grows.then(|| (v3::kind_of(seed, slot).name, Box::new(grow) as _))
    });
    let want = [
        ("forest", 4127, 6150, 996, 4784437227918256369),
        ("amber wood", 4269, 5738, 1148, 442442682911259490),
        ("old growth", 1880, 3244, 1336, 5752687886186662400),
        ("thicket", 5178, 6479, 148, 5111219798355198223),
        ("forest", 3158, 5167, 927, 5586440414320743410),
        ("old growth", 1746, 2649, 1002, 2935360095988765487),
        ("thicket", 5656, 7566, 98, 6936448553559518477),
        ("amber wood", 4310, 5777, 1108, 8838444320198753222),
    ];
    assert_eq!(got, want);
}

/// Test worlds are of version 1 for good.
#[test]
fn test_worlds_stay_the_same() {
    let worlds = [
        TestWorld::Cylinder,
        TestWorld::Hyperplane,
        TestWorld::Sphere,
    ];
    let got = worlds.map(|test| {
        let params = WorldParams {
            test,
            ..WorldParams::default()
        };
        let mut h = START;
        for (a, b) in [(0, 0), (1, 0), (0, 1), (3, -2)] {
            let t = generate(&params, spawn_slot().offset(a, b));
            fnv(&mut h, t.grain.tint);
            for c in &t.caps {
                for x in c.a.iter().chain(&c.b) {
                    fnv(&mut h, x * 1e-2);
                }
                fnv(&mut h, c.r0 * 1e-2);
            }
        }
        h
    });
    println!("{got:?}");
    let want = [
        16271861242805367774,
        9383351336643512101,
        17670645116482931065,
    ];
    assert_eq!(got, want);
}
