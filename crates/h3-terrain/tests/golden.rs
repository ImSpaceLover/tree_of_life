//! Fingerprints of the generator for fixed seeds. If this fails, generation changed:
//! if that was intended, add a new generator version instead of editing the old one.
use h3_terrain::field::FieldIndex;
use h3_terrain::lorentz::*;
use h3_terrain::params::WorldParams;
use h3_terrain::tree::{generate, spawn_slot, Tree};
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
    let tree: Tree = generate(&params, slot);
    let mut hs = 0xcbf29ce484222325u64;
    for c in &tree.caps {
        for x in c.a.iter().chain(c.b.iter()) {
            fnv(&mut hs, *x);
        }
        fnv(&mut hs, c.r0);
        fnv(&mut hs, c.r1);
    }
    let mut index = FieldIndex::new(h3_terrain::stream::FIELD_MARGIN);
    index.add_tree(&tree);
    let mut trees = HashMap::new();
    trees.insert(slot, Arc::new(tree.clone()));
    let mut hf = 0xcbf29ce484222325u64;
    for c in tree.caps.iter().take(64) {
        let up = toward(&c.a, &c.b);
        // a direction at `a` perpendicular to the branch, 1.5 radii out
        let side = snorm(&orth_to(&tangent_at(&c.a, &[0.0, 0.0, 1.0, 0.0]), &up));
        if side == [0.0; 4] || mdot(&side, &side) < 1e-6 {
            continue;
        }
        let p = exp_map(&c.a, &side, c.r0 * 1.5);
        fnv(&mut hf, index.eval(&trees, slot, &p));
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
