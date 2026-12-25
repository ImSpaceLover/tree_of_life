//! Fingerprints of the generator for fixed seeds. If this fails, generation changed:
//! if that was intended, add a new generator version instead of editing the old one.
use h3_terrain::field::FieldIndex;
use h3_terrain::lorentz::*;
use h3_terrain::params::WorldParams;
use h3_terrain::solid::{spawn_slot, BallKind, Solid};
use h3_terrain::testworld::TestWorld;
use h3_terrain::tree::{generate, seed_of};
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
    let solid: Solid = generate(&params, slot);
    let mut hs = 0xcbf29ce484222325u64;
    for c in &solid.caps {
        for x in c.a.iter().chain(c.b.iter()) {
            fnv(&mut hs, *x);
        }
        fnv(&mut hs, c.r0);
        fnv(&mut hs, c.r1);
    }
    let mut index = FieldIndex::new(h3_terrain::stream::FIELD_MARGIN);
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
                let (root, exists) = seed_of(params, slot);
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
        let t = generate(params, spawn_slot().offset(a, b));
        fnv(&mut h, t.tint);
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
            fnv(&mut h, t.tint);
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
