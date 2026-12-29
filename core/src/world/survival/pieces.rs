//! Flying chips are reconstructed from recent hits, never simulated or saved.

use super::growths::*;
use super::*;
use crate::rng::{hash_n, Rng};
use std::f64::consts::TAU;

pub struct Piece {
    pub spot: Spot,
    pub model: u8,
    pub at: LocalFrame,
    pub spin: f64,
    pub size: f32,
}

const LIMIT: usize = 96;
const LIFE: f64 = 0.7;

fn fragment(g: &Growth) -> (u8, f32) {
    let kind = match g.what {
        SPLINTER | TWIG | FLAKE | BAST | SAPLING => SPLINTERS,
        FERN | SEEDLING | TUFT | STALK | LICHEN => LEAF,
        MUSHROOMS | SHELF | GLOWCAP => CAPS,
        _ => return (g.model, g.size * 0.18),
    };
    (PREFABS[kind as usize].models[0], g.size * 0.35)
}

impl World {
    /// Newest first. A cut growth is still in the patch until it is forgotten.
    pub fn pieces(&self) -> Vec<Piece> {
        let mut pieces = Vec::new();
        let Some(s) = &self.survival else {
            return pieces;
        };
        for hit in s.growths.hits.iter().rev() {
            let age = self.now().saturating_sub(hit.at) as f64 * TICK_S;
            if age >= LIFE {
                break;
            }
            let spot = hit.spot;
            let Some(g) = s
                .growths
                .get(&spot)
                .and_then(|p| p.growths.iter().find(|g| g.index == hit.index))
            else {
                continue;
            };
            let (model, size) = fragment(g);
            let size = size * ((LIFE - age) / 0.25).min(1.) as f32;
            let start = g.prefab().middle * f64::from(g.size);
            for i in 0..if hit.broke { 9 } else { 4 } {
                let key = [
                    spot.chain as i64,
                    spot.ring.into(),
                    spot.side.into(),
                    hit.index.into(),
                    hit.at as i64,
                    i,
                ];
                let mut rng = Rng::new(hash_n(self.params.seed, &key));
                let (x, z) = (TAU * rng.next()).sin_cos();
                let aside = age * rng.range(1.2, 2.4);
                let height = start + age * (rng.range(2., 3.5) - 4.5 * age);
                let mut at = LocalFrame::new(g.frame, self.params.r_meters);
                at.step([x * aside, height.max(0.), z * aside]);
                let spin = TAU * rng.next() + age * rng.range(-12., 12.);
                pieces.push(Piece {
                    spot,
                    model,
                    at,
                    spin,
                    size,
                });
                if pieces.len() == LIMIT {
                    return pieces;
                }
            }
        }
        pieces
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::survival::tests::{branch, nearest, state};

    fn struck() -> (World, Spot, u8) {
        let mut w = branch();
        let (spot, i, _) = nearest(&w, "twig");
        assert!(w.with_survival(|s, w| s.hit(w, spot, i, 25., false)));
        (w, spot, i)
    }

    #[test]
    fn a_hit_throws_four_and_a_break_nine() {
        let (mut w, spot, i) = struck();
        let first = w.pieces();
        assert_eq!(first.len(), 4);
        assert!(first
            .iter()
            .all(|p| MODELS[p.model as usize] == "d_splinters"));
        w.engine.now += 45;
        assert!(w.with_survival(|s, w| s.hit(w, spot, i, 25., false)));
        assert_eq!(w.pieces().len(), 9);
    }

    #[test]
    fn they_rise_fall_and_end() {
        let (mut w, spot, i) = struck();
        let g = state(&w)
            .growths
            .get(&spot)
            .unwrap()
            .growths
            .iter()
            .find(|g| g.index == i)
            .unwrap();
        let foot = LocalFrame::new(g.frame, w.params.r_meters);
        let start = g.prefab().middle * g.size as f64;
        let size = g.size * 0.35;
        let now = w.now();
        for tick in 0..42 {
            w.engine.now = now + tick;
            let pieces = w.pieces();
            assert_eq!(pieces.len(), 4);
            for p in pieces {
                let height = foot.to_m(&p.at.anchor.pos())[1];
                assert!(height >= -1e-6);
                if tick == 0 {
                    assert!((height - start).abs() < 1e-6);
                }
                if tick == 6 {
                    assert!(height > start);
                }
                if tick == 41 {
                    assert!(height < start && p.size < size * 0.1);
                }
            }
        }
        w.engine.now = now + 45;
        assert!(w.pieces().is_empty());
    }

    #[test]
    fn the_same_hit_looks_the_same() {
        let (mut w, _, _) = struck();
        w.engine.now += 10;
        let flight = || {
            w.pieces()
                .into_iter()
                .map(|p| (p.at.anchor.m, p.spin, p.model, p.size))
                .collect::<Vec<_>>()
        };
        let first = flight();
        assert_ne!(first[0], first[1]);
        assert_eq!(first, flight());
    }

    #[test]
    fn never_too_many() {
        let (mut w, spot, i) = struck();
        let now = w.now();
        let (last, j, _) = nearest(&w, "fern");
        let g = &mut w.survival.as_mut().unwrap().growths;
        for _ in 0..46 {
            g.show(spot, i, now, false);
        }
        g.show(last, j, now, false);
        assert_eq!(g.hits.len(), 48);
        let pieces = w.pieces();
        assert_eq!(pieces.len(), 96);
        assert_eq!(MODELS[pieces[0].model as usize], "d_leaf");
        w.survival.as_mut().unwrap().growths.forget();
        assert!(w.pieces().is_empty());
    }
}
