//! From the planes of a picture to pixels.

use super::Setup;
use super::picture::Picture;

/// Fractions of 2^14, in BT.601 with the whole range from 0 to 255.
const V_TO_RED: i32 = 22970;
const U_TO_GREEN: i32 = -5638;
const V_TO_GREEN: i32 = -11700;
const U_TO_BLUE: i32 = 29032;

/// Writes RGBA pixels. The colors are smoothed between the pixels, as the library of the game does. The alpha is left
/// out: where it is neither 0 nor 255, the luma is never above it, so the colors seem to be those over black.
pub fn paint(picture: &Picture, setup: &Setup, out: &mut [u8]) {
    let (width, height) = (setup.width, setup.height);
    let mut colors = [vec![0i16; width], vec![0i16; width]];
    let half = width.div_ceil(2);
    let mut mixed = vec![0u16; half];
    for (y, out) in out.chunks_exact_mut(4 * width).take(height).enumerate() {
        // The nearest row of colors counts for three quarters, and the next one for the last quarter.
        let near = y / 2;
        let far = if y % 2 == 0 { near.saturating_sub(1) } else { (near + 1).min(height.div_ceil(2) - 1) };
        for (plane, color) in colors.iter_mut().enumerate() {
            let (data, pitch) = (&picture.planes[plane + 1], picture.pitch[plane + 1]);
            let row = |y: usize| &data[y * pitch..][..half];
            for ((mixed, &near), &far) in mixed.iter_mut().zip(row(near)).zip(row(far)) {
                *mixed = 3 * u16::from(near) + u16::from(far);
            }
            let level = |near: u16, far: u16| ((3 * near + far + 8) >> 4) as i16 - 128;
            color[0] = level(mixed[0], mixed[0]);
            // Two pixels between two samples.
            for (pair, two) in color[1..].as_chunks_mut::<2>().0.iter_mut().zip(mixed.windows(2)) {
                pair[0] = level(two[0], two[1]);
                pair[1] = level(two[1], two[0]);
            }
            if width % 2 == 0 {
                color[width - 1] = level(mixed[half - 1], mixed[half - 1]);
            }
        }
        let [v, u] = &colors;
        let luma = &picture.planes[0][y * picture.pitch[0]..][..width];
        for (((out, &y), &u), &v) in out.as_chunks_mut::<4>().0.iter_mut().zip(luma).zip(u).zip(v) {
            let (y, u, v) = ((i32::from(y) << 14) + (1 << 13), i32::from(u), i32::from(v));
            let red = (y + V_TO_RED * v) >> 14;
            let green = (y + U_TO_GREEN * u + V_TO_GREEN * v) >> 14;
            let blue = (y + U_TO_BLUE * u) >> 14;
            *out = [red.clamp(0, 255) as u8, green.clamp(0, 255) as u8, blue.clamp(0, 255) as u8, 255];
        }
    }
}
