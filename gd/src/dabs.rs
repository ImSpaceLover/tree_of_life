//! The dabs that clumps of leaves are painted with: a grey tile of overlapping brush
//! strokes, each in a tone of its own. The shader reads it in several sizes and lets it
//! shift the light, so a clump gets patches of light and shade with clean edges.

use godot::classes::image::Format;
use godot::classes::{Image, ImageTexture};
use godot::prelude::*;
use h3core::rng::Rng;

const SIZE: usize = 256;
/// Enough to cover the tile several times over: no gap shows what is below.
const COUNT: usize = 420;
/// Half the length and width of a dab, as parts of the tile, and how much they vary.
const LONG: f64 = 0.085;
const WIDE: f64 = 0.045;
/// Tone at the tip of a dab against that at its stem.
const FADE: f64 = 0.16;

/// Grey values of a `size`² tile that repeats without a seam. Their mean is a half, so
/// from afar, where the dabs melt together, they change nothing.
fn paint(size: usize) -> Vec<u8> {
    let mut dice = Rng::new(7);
    let mut tone = vec![0.5f64; size * size];
    for _ in 0..COUNT {
        let (cx, cy) = (dice.next(), dice.next());
        let (sin, cos) = (std::f64::consts::TAU * dice.next()).sin_cos();
        let big = dice.range(0.7, 1.3);
        let (long, wide) = (LONG * big, WIDE * big * dice.range(0.8, 1.25));
        let (t, wave) = (dice.next(), dice.range(0.0, 6.0));
        let reach = (long * size as f64).ceil() as i64 + 1;
        let (px, py) = (cx * size as f64, cy * size as f64);
        for y in -reach..=reach {
            for x in -reach..=reach {
                let (gx, gy) = (px.floor() as i64 + x, py.floor() as i64 + y);
                let dx = (gx as f64 + 0.5 - px) / size as f64;
                let dy = (gy as f64 + 0.5 - py) / size as f64;
                let (u, v) = ((dx * cos + dy * sin) / long, (dy * cos - dx * sin) / wide);
                // round at the stem, pointed at the tip, with a slightly uneven edge
                let half = (1.0 - u * u).max(0.0).powf(if u > 0.0 { 0.9 } else { 0.5 });
                let edge = half * (1.0 + 0.10 * (9.0 * u + wave).sin()) - v.abs();
                // about one pixel soft
                let cover = (edge * wide * size as f64 + 0.5).clamp(0.0, 1.0);
                if u.abs() < 1.0 && cover > 0.0 {
                    let at = |g: i64| g.rem_euclid(size as i64) as usize;
                    let old = &mut tone[at(gy) * size + at(gx)];
                    *old += (t + FADE * u - *old) * cover;
                }
            }
        }
    }
    let mean = tone.iter().sum::<f64>() / tone.len() as f64;
    let grey = |t: &f64| ((t - mean + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
    tone.iter().map(grey).collect()
}

/// The tile, with smaller versions of itself for clumps far away.
pub(crate) fn texture() -> Option<Gd<ImageTexture>> {
    let data = PackedByteArray::from(paint(SIZE));
    let size = SIZE as i32;
    let mut image = Image::create_from_data(size, size, false, Format::L8, &data)?;
    image.generate_mipmaps();
    ImageTexture::create_from_image(&image)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tile_repeats_and_is_grey_on_average() {
        let n = 128;
        let tile = paint(n);
        let mean = tile.iter().map(|x| *x as f64).sum::<f64>() / tile.len() as f64;
        assert!((mean / 255.0 - 0.5).abs() < 0.02, "{mean}");
        // a step over the edge of the tile is no larger than one inside it
        let step = |a: usize, b: usize| {
            let row = |y: usize| tile[y * n + a].abs_diff(tile[y * n + b]) as f64;
            let col = |x: usize| tile[a * n + x].abs_diff(tile[b * n + x]) as f64;
            (0..n).map(|i| row(i) + col(i)).sum::<f64>()
        };
        let inside: f64 = (1..n).map(|i| step(i - 1, i)).fold(0.0, f64::max);
        assert!(step(n - 1, 0) <= inside, "{} {inside}", step(n - 1, 0));
        // dark dabs and light ones
        let share = |f: fn(u8) -> bool| tile.iter().filter(|x| f(**x)).count() * 100 / tile.len();
        assert!(share(|x| x < 80) > 10 && share(|x| x > 175) > 10);
    }
}
