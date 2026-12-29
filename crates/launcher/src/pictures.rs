//! The pictures of the window. The logo is ours. The others are in the game of the player, and none of them is shared.

use sgp_engine::{Area, Game, Image};

/// How many times smaller than its picture a shadow is, and the room around it.
pub const SHADOW: usize = 4;
pub const AROUND: usize = 24;

/// The name of the program, drawn for it.
pub fn logo() -> Option<Image> {
    Image::decode(include_bytes!("../assets/logo.png")).ok()
}

/// What the game lends. A missing picture is not drawn.
#[derive(Default)]
pub struct Pictures {
    pub blueprint: Option<Image>,
    pub title: Option<Image>,
    pub kurisu: Option<Image>,
    pub shadow: Option<Image>,
}

impl Pictures {
    /// Reads them, and says why some are missing.
    pub fn read(game: &Game) -> (Self, Vec<String>) {
        let mut reasons = Vec::new();
        let mut pair = |result: Result<[Image; 2], String>| match result {
            Ok([first, second]) => (Some(first), Some(second)),
            Err(reason) => {
                reasons.push(reason);
                (None, None)
            }
        };
        let [screen, character] = std::thread::scope(|scope| {
            let threads = [scope.spawn(|| title_screen(game)), scope.spawn(|| kurisu(game))];
            threads.map(|thread| thread.join().unwrap_or_else(|_| Err("unknown picture".to_owned())))
        });
        let ((blueprint, title), (kurisu, shadow)) = (pair(screen), pair(character));
        (Self { blueprint, title, kurisu, shadow }, reasons)
    }
}

fn picture(game: &Game, archive: &str, name: &str) -> Result<Image, String> {
    let file = game.file(archive, name).map_err(|error| error.to_string())?;
    Image::decode(&file).map_err(|reason| format!("{name}: {reason}"))
}

fn title_screen(game: &Game) -> Result<[Image; 2], String> {
    let picture = picture(game, "system", "TITLE_CHIP.DDS")?;
    let cut = |area: Area| {
        if picture.area().holds(area) { Ok(picture.part(area)) } else { Err("the title screen is too small") }
    };
    Ok([lines(&cut(Area::sized(96, 0, 1726, 732))?), letters(&cut(Area::sized(810, 735, 1020, 170))?)])
}

fn kurisu(game: &Game) -> Result<[Image; 2], String> {
    let sheet = picture(game, "chara", "CRS_BLA.png")?;
    let layout = game.file("chara", "CRS_BLA_.lay").map_err(|error| error.to_string())?;
    let picture = character(&sheet, &layout).ok_or("CRS_BLA_.lay: unknown layout")?;
    let shadow = shadow(&picture);
    Ok([picture, shadow])
}

/// A character. The game keeps it in squares of 30 pixels, and says where each one goes.
fn character(sheet: &Image, layout: &[u8]) -> Option<Image> {
    const SQUARE: i32 = 30;
    /// The body, then the first face and the first mouth.
    const PARTS: [u32; 3] = [1, 0x2000_0001, 0x4000_0100];
    const LARGEST: i32 = 4096;
    let words = layout.as_chunks::<4>().0;
    let word = |at: usize| words.get(at).map(|word| u32::from_le_bytes(*word));
    let count = word(0)? as usize;
    let squares = words.get(count.checked_mul(3)?.checked_add(2)?..)?.as_chunks::<4>().0;
    let mut places = Vec::new();
    for wanted in PARTS {
        for part in (0..count).map(|part| 2 + 3 * part) {
            if word(part)? == wanted {
                let (first, length) = (word(part + 1)? as usize, word(part + 2)? as usize);
                let squares = squares.get(first..first.checked_add(length)?)?;
                places.extend(squares.iter().map(|square| square.map(|side| f32::from_le_bytes(side) as i32)));
            }
        }
    }
    let area = |[x, y, ..]: [i32; 4]| Area::sized(x, y, SQUARE, SQUARE);
    // Far from any picture, the sides could not even be added.
    if places.iter().flatten().any(|side| side.abs() > LARGEST) {
        return None;
    }
    let whole = places.iter().copied().map(area).reduce(Area::with)?;
    let mut picture = Image::filled(whole.width(), whole.height(), [0; 4]);
    for place in places {
        let from = Area::sized(place[2], place[3], SQUARE, SQUARE);
        if !sheet.area().holds(from) {
            return None;
        }
        picture.lay(&sheet.part(from), place[0] - whole.0, place[1] - whole.1);
    }
    Some(picture)
}

fn rise(value: f32, from: f32, to: f32) -> f32 {
    let part = ((value - from) / (to - from)).clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

/// A white picture, from its opacity.
fn white(like: &Image, opacity: impl Iterator<Item = f32>) -> Image {
    let pixels = opacity.flat_map(|opacity| [255, 255, 255, (opacity * 255.0) as u8]).collect();
    Image { width: like.width, height: like.height, pixels }
}

/// The letters of the title: what is purely white, without the colored cogs.
fn letters(picture: &Image) -> Image {
    let pixels = picture.pixels.as_chunks::<4>().0;
    white(picture, pixels.iter().map(|&[red, green, blue, _]| rise(red.min(green).min(blue).into(), 120.0, 235.0)))
}

/// The lines of the blueprint: what is lighter than what is around it.
fn lines(picture: &Image) -> Image {
    let gray = |&[red, green, blue, _]: &[u8; 4]| {
        ((299 * u32::from(red) + 587 * u32::from(green) + 114 * u32::from(blue)) / 1000) as u8
    };
    let grays: Vec<u8> = picture.pixels.as_chunks().0.iter().map(gray).collect();
    let ground = median(&grays, picture.width, picture.height);
    let mut light: Vec<f32> = grays.iter().map(|&gray| gray.into()).collect();
    blur(&mut light, picture.width, picture.height, 40);
    let each = grays.iter().zip(&ground).zip(&light);
    let opacity = |((gray, ground), light): ((&u8, &u8), &f32)| {
        rise(f32::from(gray.saturating_sub(*ground)) / (40.0 + light * 0.45), 0.10, 0.75)
    };
    white(picture, each.map(opacity))
}

/// The middle value of a square of 15 pixels. The counts go from one column to the next.
fn median(grays: &[u8], width: usize, height: usize) -> Vec<u8> {
    const REACH: usize = 7;
    let mut out = vec![0; grays.len()];
    let cores = std::thread::available_parallelism().map_or(2, usize::from).clamp(1, 6);
    let band = height.div_ceil(cores);
    std::thread::scope(|scope| {
        for (number, out) in out.chunks_mut(band * width).enumerate() {
            scope.spawn(move || {
                for (row, out) in out.chunks_mut(width).enumerate() {
                    let y = number * band + row;
                    let rows = y.saturating_sub(REACH)..=(y + REACH).min(height - 1);
                    let column = |x: usize| rows.clone().map(move |y| usize::from(grays[y * width + x]));
                    let mut counts = [0u16; 256];
                    let mut total = 0;
                    for x in 0..REACH.min(width) {
                        column(x).for_each(|gray| counts[gray] += 1);
                        total += rows.clone().count();
                    }
                    for (x, out) in out.iter_mut().enumerate() {
                        if x + REACH < width {
                            column(x + REACH).for_each(|gray| counts[gray] += 1);
                            total += rows.clone().count();
                        }
                        if x > REACH {
                            column(x - REACH - 1).for_each(|gray| counts[gray] -= 1);
                            total -= rows.clone().count();
                        }
                        let mut seen = 0;
                        let is_middle = |count: &u16| {
                            seen += usize::from(*count);
                            seen * 2 > total
                        };
                        *out = counts.iter().position(is_middle).unwrap_or(0) as u8;
                    }
                }
            });
        }
    });
    out
}

/// Three averages in a row, which is close to a Gaussian blur.
fn blur(values: &mut Vec<f32>, width: usize, height: usize, reach: usize) {
    for _ in 0..3 {
        *values = averages(values, width, reach);
        *values = turned(&averages(&turned(values, width), height, reach), height);
    }
}

fn turned(values: &[f32], width: usize) -> Vec<f32> {
    (0..width).flat_map(|x| values.iter().skip(x).step_by(width).copied()).collect()
}

fn averages(values: &[f32], width: usize, reach: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(values.len());
    for row in values.chunks(width) {
        let mut sum: f32 = row[..reach.min(width)].iter().sum();
        for x in 0..width {
            sum += row.get(x + reach).copied().unwrap_or_default();
            sum -= if x > reach { row[x - reach - 1] } else { 0.0 };
            out.push(sum / ((x + reach).min(width - 1) + 1 - x.saturating_sub(reach)) as f32);
        }
    }
    out
}

/// A soft shadow, smaller than the picture.
fn shadow(picture: &Image) -> Image {
    let (width, height) = (picture.width / SHADOW + 2 * AROUND, picture.height / SHADOW + 2 * AROUND);
    let mut opacity = vec![0.0; width * height];
    for y in 0..picture.height / SHADOW {
        let row = picture.row(y * SHADOW).iter().step_by(SHADOW).take(picture.width / SHADOW);
        for (x, pixel) in row.enumerate() {
            opacity[(y + AROUND) * width + x + AROUND] = f32::from(pixel[3]) / 255.0;
        }
    }
    blur(&mut opacity, width, height, 5);
    let pixels = opacity.iter().flat_map(|opacity| [28, 31, 90, (opacity * 85.0) as u8]).collect();
    Image { width, height, pixels }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two squares of the body, then a face over one of them.
    #[test]
    fn puts_a_character_together() {
        let color =
            |x: usize, y: usize| [[[255, 0, 0, 255], [0, 255, 0, 255]], [[0, 0, 255, 255], [0; 4]]][y / 30][x / 30];
        let pixels = (0..60 * 60).flat_map(|at| color(at % 60, at / 60)).collect();
        let sheet = Image { width: 60, height: 60, pixels };
        let parts = [2u32, 3, 1, 0, 2, 0x2000_0001, 2, 1].iter().flat_map(|word| word.to_le_bytes());
        let squares = [-10.0f32, 5.0, 0.0, 0.0, 20.0, 5.0, 30.0, 0.0, 20.0, 5.0, 0.0, 30.0];
        let layout: Vec<u8> = parts.chain(squares.iter().flat_map(|side| side.to_le_bytes())).collect();
        let picture = character(&sheet, &layout).unwrap();
        assert_eq!((picture.width, picture.height), (60, 30));
        assert_eq!((picture.row(0)[0], picture.row(0)[59]), ([255, 0, 0, 255], [0, 0, 255, 255]));
        assert!(character(&sheet, &layout[..40]).is_none() && character(&sheet, &[0; 8]).is_none());
        assert!(character(&sheet, &[0xFF; 80]).is_none() && character(&sheet, &[]).is_none());
        let far = [&layout[..32], &f32::MAX.to_le_bytes(), &layout[36..]].concat();
        assert!(character(&sheet, &far).is_none());
    }

    #[test]
    fn lines_are_lighter_than_their_ground() {
        let mut picture = Image::filled(60, 40, [60, 60, 90, 255]);
        for x in 0..60 {
            picture.pixels[(20 * 60 + x) * 4..][..3].fill(200);
        }
        let lines = lines(&picture);
        assert_eq!((lines.row(20)[30][3], lines.row(10)[30][3]), (255, 0));
        let letters = letters(&Image::filled(2, 1, [255; 4]));
        assert_eq!(letters.row(0)[0], [255; 4]);
        let shadow = shadow(&Image::filled(40, 40, [0, 0, 0, 255]));
        assert_eq!((shadow.width, shadow.height), (58, 58));
        assert!(shadow.row(29)[29][3] > 20 && shadow.row(0)[0][3] == 0);
    }
}
