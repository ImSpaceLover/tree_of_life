//! Deterministic hashing and a small PRNG, so the same seed always gives the same world.

#[inline]
pub fn h32(a: u32) -> u32 {
    let mut a = a;
    a = (a ^ (a >> 16)).wrapping_mul(0x7feb_352d);
    a = (a ^ (a >> 15)).wrapping_mul(0x846c_a68b);
    a ^ (a >> 16)
}

/// Hash a seed and a list of (possibly large or negative) integers.
pub fn hash_n(seed: u32, xs: &[i64]) -> u32 {
    let mut h = h32(0x9e37_79b9 ^ seed);
    for &x in xs {
        let lo = x as u64 as u32;
        let hi = ((x as u64) >> 32) as u32;
        h = h32((h ^ lo).wrapping_add(0x632b_e5ab));
        h = h32(h ^ hi ^ 0x2545_f491);
    }
    h
}

/// Mulberry32.
#[derive(Clone)]
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Rng {
        Rng(seed)
    }
    #[inline]
    #[allow(clippy::should_implement_trait)] // a small deterministic RNG, not an iterator
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(1 | t);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        ((t ^ (t >> 14)) as f64) / 4_294_967_296.0
    }
    #[inline]
    pub fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deterministic_and_spread() {
        assert_eq!(hash_n(7, &[1, -2, 3]), hash_n(7, &[1, -2, 3]));
        assert_ne!(hash_n(7, &[1, -2, 3]), hash_n(7, &[1, -2, 4]));
        assert_ne!(hash_n(7, &[1 << 40]), hash_n(7, &[0]));
        let mut r = Rng::new(42);
        let mean: f64 = (0..10000).map(|_| r.next()).sum::<f64>() / 10000.0;
        assert!((mean - 0.5).abs() < 0.02);
    }
}
