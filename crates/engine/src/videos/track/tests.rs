use super::field::HEIGHT;
use super::*;
use crate::videos::plane::Plane;

const RATE: f64 = 30_000.0 / 1001.0;
/// The surface of the tests, where it is drawn flat.
const PANEL: [[f64; 2]; 4] = [[654.0, 90.0], [1275.0, 90.0], [1275.0, 849.0], [654.0, 849.0]];

/// A number from 0 to 1, always the same for a place.
fn noise(x: i64, y: i64, seed: i64) -> f64 {
    let mut value = (x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663) ^ seed.wrapping_mul(83_492_791)) as u64;
    value = (value ^ value >> 31).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    value = (value ^ value >> 29).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    (value >> 40) as f64 / (1u64 << 24) as f64
}

/// Soft spots of some size, from 0 to 1.
fn spots([x, y]: [f64; 2], size: f64, seed: i64) -> f64 {
    let ([x, y], [column, row]) = ([x / size, y / size], [(x / size).floor(), (y / size).floor()]);
    let [x, y] = [x - column, y - row].map(|part| part * part * (3.0 - 2.0 * part));
    let at = |right: i64, down: i64| noise(column as i64 + right, row as i64 + down, seed);
    let [top, bottom] = [0, 1].map(|down| at(0, down) + (at(1, down) - at(0, down)) * x);
    top + (bottom - top) * y
}

/// A phone: a dark side around a screen with some rows of words.
fn panel([x, y]: [f64; 2]) -> f64 {
    let [left, top, right, bottom] = [PANEL[0][0], PANEL[0][1], PANEL[2][0], PANEL[2][1]];
    let inside = (x - left).min(right - x).min(y - top).min(bottom - y);
    let (row, height) = (((y - top) / 60.0).floor() as i64, (y - top).rem_euclid(60.0));
    let is_a_word = (18.0..42.0).contains(&height) && noise((x / 24.0).floor() as i64, row, 5) > 0.35;
    let screen = 150.0 + 70.0 * spots([x, y], 160.0, 3) - if is_a_word { 90.0 } else { 0.0 };
    30.0 + (screen - 30.0) * (inside / 6.0).clamp(0.0, 1.0)
}

/// A video whose surface moves in a way that is known.
struct Scene {
    count: u32,
    /// From where the surface is drawn to where it is.
    place: fn(f64) -> Plane,
    blur: fn(f64) -> [f64; 2],
    flat: Vec<f64>,
    pixels: Vec<u8>,
}

impl Scene {
    fn new(count: u32, place: fn(f64) -> Plane) -> Self {
        let flat = grid().map(panel).collect();
        Self { count, place, blur: |_| [0.0; 2], flat, pixels: Vec::new() }
    }

    /// From 0 to 1.
    fn moment(&self, number: u32) -> f64 {
        f64::from(number) / f64::from(self.count - 1)
    }

    fn corners(&self, number: u32) -> [[f64; 2]; 4] {
        PANEL.map(|corner| (self.place)(self.moment(number)).place(corner).unwrap())
    }

    fn span(&self, start: u32) -> Span {
        Span { start, first: 0, last: self.count - 1, rate: RATE }
    }

    fn follow(&mut self, start: u32) -> Followed<10> {
        let (span, corners) = (self.span(start), self.corners(start));
        follow_surface(self, span, corners, &Progress::default()).unwrap()
    }
}

/// The middle of the pixels of the search, on the screen.
fn grid() -> impl Iterator<Item = [f64; 2]> {
    (0..HEIGHT).flat_map(|row| (0..WIDTH).map(move |column| [column, row].map(|side| (side as f64 + MIDDLE) * SCALE)))
}

/// A real Gaussian.
fn blurred(values: &[f64], [across, down]: [f64; 2]) -> Vec<f64> {
    let mut values = values.to_vec();
    for (deviation, step, length) in [(across, 1, WIDTH), (down, WIDTH, HEIGHT)] {
        if deviation == 0.0 {
            continue;
        }
        let reach = (deviation * 4.0).ceil() as i64;
        let shares: Vec<_> = (-reach..=reach).map(|by| (-0.5 * (by as f64 / deviation).powi(2)).exp()).collect();
        let all: f64 = shares.iter().sum();
        let value = |at: usize| {
            let (place, first) = (at / step % length, at - at / step % length * step);
            let near = |by: i64| (place as i64 + by).clamp(0, length as i64 - 1) as usize;
            (-reach..=reach).zip(&shares).map(|(by, share)| values[first + near(by) * step] * share).sum::<f64>() / all
        };
        values = (0..values.len()).map(value).collect();
    }
    values
}

impl Images for Scene {
    fn gray(&mut self, number: u32) -> Result<Gray<'_>> {
        let moment = self.moment(number);
        let back = (self.place)(moment).inverse().unwrap();
        let flat = blurred(&self.flat, (self.blur)(moment));
        let draw = |[x, y]: [f64; 2]| {
            let behind = 40.0 + 120.0 * spots([x + moment * 90.0, y], 130.0, 1) + 50.0 * spots([x, y], 37.0, 2);
            let on = back.place([x, y]).map(|place| place.map(|side| side / SCALE - MIDDLE));
            // The side of the phone goes on around its screen.
            let [left, top, right, bottom] = [198.0, 8.0, 446.0, 306.0];
            let Some([x, y]) = on.filter(|[x, y]| (left..right).contains(x) && (top..bottom).contains(y)) else {
                return behind;
            };
            let (at, x, y) = (y as usize * WIDTH + x as usize, x.fract(), y.fract());
            let [top, bottom] = [at, at + WIDTH].map(|at| flat[at] + (flat[at + 1] - flat[at]) * x);
            top + (bottom - top) * y
        };
        let grain = |at: usize| (noise(at as i64, number.into(), 9) - 0.5) * 8.0;
        self.pixels = grid().map(draw).enumerate().map(|(at, value)| (value + grain(at)).round() as u8).collect();
        Ok(Gray { width: WIDTH, height: HEIGHT, pitch: WIDTH, pixels: &self.pixels })
    }
}

/// The corners and the blur of a path at an image.
fn at(path: &[Row<10>], number: u32) -> ([[f64; 2]; 4], [f64; 2]) {
    let row = Row { at: Time::default(), values: Row::between(path, Time::of_image(number, RATE)) };
    (row.corners(), [row.values[8], row.values[9]])
}

fn farthest(a: &[[f64; 2]; 4], b: &[[f64; 2]; 4]) -> f64 {
    a.iter().zip(b).map(|(a, b)| gap(a, b)).fold(0.0, f64::max)
}

fn gap(a: &[f64; 2], b: &[f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The top side of a surface, in degrees.
fn angle([a, b, ..]: &[[f64; 2]; 4]) -> f64 {
    (b[1] - a[1]).atan2(b[0] - a[0]).to_degrees()
}

/// Turns, enlarges, leans and moves the surface around its middle.
fn moved(turn: f64, size: f64, lean: f64, by: [f64; 2]) -> Plane {
    let [x, y] = [964.5, 469.5];
    let lean = Plane([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, lean, lean * 0.6, 1.0]);
    let around = Plane::shifted([-x, -y]).then(Plane::scaled([size; 2])).then(Plane::turned(turn, [0.0; 2])).then(lean);
    around.then(Plane::shifted([x + by[0], y + by[1]]))
}

/// Follows a known move from an image, and looks at how far from it each image is.
fn follow_a_move(mut scene: Scene, start: u32) -> Followed<10> {
    let found = scene.follow(start);
    let (mut worst, mut worst_angle) = (0.0f64, 0.0f64);
    for number in 0..scene.count {
        let ((corners, _), real) = (at(&found.path, number), scene.corners(number));
        worst = worst.max(farthest(&corners, &real));
        worst_angle = worst_angle.max((angle(&corners) - angle(&real)).abs());
    }
    assert!(found.images.iter().all(|seen| seen.quality.is_some_and(|quality| quality > 0.9)));
    assert!(worst < 1.2 && worst_angle < 0.3, "{worst:.2} pixels, {worst_angle:.2} degrees");
    assert_eq!((found.first, found.last), (0, scene.count - 1));
    found
}

/// Comes from the side, small, turned and leaned.
fn coming(moment: f64, lean: f64) -> Plane {
    let far = (1.0 - moment).powi(2);
    moved(35.0 * far, 1.0 - 0.45 * far, lean * far, [450.0 * far, 180.0 * far * (moment * 3.0).sin()])
}

const LEAN: f64 = 0.0011 / SCALE;

fn blur_of_a_coming(moment: f64) -> [f64; 2] {
    [6.0, 1.5].map(|blur| blur * (1.0 - moment).powi(2))
}

/// What the program where this search was tried first finds on the same images.
const MODEL: [(u32, [f64; 10]); 4] = [
    (0, [1393.08, 181.87, 1654.90, 401.59, 1433.20, 721.52, 1133.15, 548.86, 15.00, 4.50]),
    (5, [1123.13, 172.84, 1536.35, 370.31, 1341.84, 852.44, 915.40, 718.50, 12.00, 4.50]),
    (10, [900.19, 135.34, 1426.01, 262.72, 1296.80, 877.95, 778.19, 797.43, 6.75, 2.25]),
    (16, [724.77, 97.26, 1322.73, 138.94, 1278.06, 857.59, 687.26, 831.66, 2.25, 2.25]),
];

#[test]
fn follows_a_surface_that_moves() {
    let scene = Scene::new(24, |t| moved(0.0, 1.0, 0.0, [(t * 5.0).sin() * 240.0, (t * 7.0).sin() * 90.0]));
    follow_a_move(scene, 11);
}

#[test]
fn follows_a_surface_that_gets_larger() {
    follow_a_move(Scene::new(24, |t| moved(0.0, 0.55 + 0.45 * t, 0.0, [300.0 * (1.0 - t), 0.0])), 23);
}

#[test]
fn follows_a_surface_that_turns() {
    follow_a_move(Scene::new(24, |t| moved(50.0 * (t - 0.5), 1.0, 0.0, [0.0; 2])), 12);
}

#[test]
fn follows_a_surface_that_leans() {
    follow_a_move(Scene::new(24, |t| coming(t, LEAN)), 23);
}

/// How much of the surface is on the screen, from 0 to 1, and how far from it this part is put at worst.
fn visible(corners: &[[f64; 2]; 4], real: &[[f64; 2]; 4]) -> (f64, f64) {
    const STEPS: usize = 40;
    let [found, real] = [corners, real].map(|corners| Plane::between(&PANEL, corners).unwrap());
    let [[left, top], _, [right, bottom], _] = PANEL;
    let point = |number: usize| {
        let [across, down] = [number % STEPS, number / STEPS].map(|step| (step as f64 + 0.5) / STEPS as f64);
        [left + (right - left) * across, top + (bottom - top) * down]
    };
    let there = (0..STEPS * STEPS).map(point).map(|point| (found.place(point), real.place(point).unwrap()));
    let there: Vec<_> =
        there.filter(|(_, [x, y])| (0.0..SCREEN[0]).contains(x) && (0.0..SCREEN[1]).contains(y)).collect();
    let far = there.iter().map(|(found, real)| found.map_or(f64::MAX, |found| gap(&found, real)));
    (there.len() as f64 / (STEPS * STEPS) as f64, far.fold(0.0, f64::max))
}

#[test]
fn follows_a_surface_until_it_leaves_the_screen() {
    let places: [fn(f64) -> Plane; 3] = [
        |t| moved(0.0, 1.0, 0.0, [900.0 + t * 500.0, 0.0]),
        |t| moved(0.0, 1.0, 0.0, [0.0, 600.0 + t * 500.0]),
        |t| moved(6.0 + 12.0 * t, 1.0, 0.0, [-800.0 - t * 700.0, 60.0 + 40.0 * t]),
    ];
    for (number, place) in places.into_iter().enumerate() {
        let mut scene = Scene::new(24, place);
        let found = scene.follow(0);
        for image in 0..scene.count {
            let (part, far) = visible(&at(&found.path, image).0, &scene.corners(image));
            assert!(part < 0.06 || far < 2.0, "{number}: {far:.1} pixels at {image}, where {part:.2} of it is left");
        }
        assert!(visible(&PANEL, &scene.corners(found.last)).0 < 0.1, "{number}: it is lost too soon");
    }
}

#[test]
fn follows_a_blurred_surface() {
    let blur = blur_of_a_coming;
    let found = follow_a_move(Scene { blur, ..Scene::new(24, |t| coming(t, LEAN)) }, 23);
    for (number, wanted) in MODEL {
        let wanted = Row { at: Time::default(), values: wanted };
        let (corners, blur) = at(&found.path, number);
        assert!(farthest(&corners, &wanted.corners()) < 0.1, "{number}: {corners:?}");
        assert_eq!(blur, wanted.values[8..], "{number}");
        let real = blur_of_a_coming(f64::from(number) / 23.0);
        assert!(blur.iter().zip(real).all(|(blur, real)| (blur / SCALE - real).abs() < 1.5), "{number}: {blur:?}");
    }
}

#[test]
fn follows_a_point_that_turns() {
    // More than half a turn: the angle goes on.
    let mut scene = Scene::new(30, |t| moved(230.0 * t, 1.0, 0.0, [60.0 * t, -40.0 * t]));
    let point = [1010.0, 560.0];
    let place = |t: f64| moved(230.0 * t, 1.0, 0.0, [60.0 * t, -40.0 * t]).place(point).unwrap();
    let (span, start) = (scene.span(10), scene.moment(10));
    let found = follow_point(&mut scene, span, place(start), &Progress::default()).unwrap();
    assert_eq!(found.path.len(), 30);
    for (number, row) in found.path.iter().enumerate() {
        let t = scene.moment(number as u32);
        let ([x, y, angle], [real_x, real_y]) = (row.values, place(t));
        let (far, turned) = ((x - real_x).hypot(y - real_y), angle - 230.0 * (t - start));
        assert!(far < 1.2 && turned.abs() < 0.3, "{number}: {far:.2} pixels, {turned:.2} degrees");
    }
}

/// Images that are drawn once, and shown again.
struct Album {
    images: Vec<Vec<u8>>,
    /// Which one is at a number.
    shown: fn(u32) -> usize,
    asked: Vec<u32>,
}

/// A phone, the same with a small grain, what is there without it, and a flash.
impl Album {
    fn new(shown: fn(u32) -> usize) -> Self {
        let mut scene = Scene::new(2, |_| Plane::SAME);
        let phone = scene.gray(0).unwrap().pixels.to_vec();
        let grainy = phone.iter().enumerate().map(|(at, &pixel)| pixel.saturating_add((at % 3 == 0).into())).collect();
        let mut far = Scene::new(2, |_| Plane::shifted([5000.0, 0.0]));
        let nothing = far.gray(0).unwrap().pixels.to_vec();
        Self { images: vec![phone, grainy, nothing, vec![255; WIDTH * HEIGHT]], shown, asked: Vec::new() }
    }

    fn follow(&mut self, start: u32, count: u32) -> Followed<10> {
        let span = Span { start, first: 0, last: count - 1, rate: RATE };
        let progress = Progress::default();
        let found = follow_surface(self, span, PANEL, &progress).unwrap();
        assert!(progress.fraction() <= 1.0);
        found
    }
}

/// Numbers that are not an image of an album.
const EMPTY: usize = 10;
const BROKEN: usize = 11;

impl Images for Album {
    fn gray(&mut self, number: u32) -> Result<Gray<'_>> {
        self.asked.push(number);
        let image = (self.shown)(number);
        if image == BROKEN {
            return Err(Error::game_file("a.bk2", "broken"));
        }
        let pixels = self.images.get(image).map_or(&[][..], Vec::as_slice);
        let height = if image == EMPTY { 0 } else { HEIGHT };
        Ok(Gray { width: WIDTH, height, pitch: WIDTH, pixels })
    }
}

fn times<const N: usize>(rows: &[Row<N>]) -> Vec<u32> {
    rows.iter().map(|row| row.at.image(RATE)).collect()
}

fn lost(found: &Followed<10>) -> Vec<u32> {
    found.images.iter().filter(|seen| seen.quality.is_none()).map(|seen| seen.image).collect()
}

#[test]
fn a_surface_that_does_not_move_keeps_its_place() {
    let mut album = Album::new(|number| (number % 2) as usize);
    let found = album.follow(150, 200);
    assert_eq!(times(&found.path), [0, 150, 199], "no row says the same thing as those around it");
    assert!(found.path.iter().all(|row| row.corners() == PANEL && row.values[8..] == [0.0; 2]));
    assert!(matches!(found.ends, [Some(End::Done), Some(End::Done)]));
    // The images are read in the order of the video, except when the search goes back.
    let order: Vec<_> = (150..200).chain(86..150).chain(22..86).chain(0..22).collect();
    assert_eq!(album.asked, order);
}

#[test]
fn an_image_where_the_surface_is_lost_is_skipped() {
    // Some flashes, and an image without any pixel.
    let shown = |number: u32| match number {
        8 | 13 | 14 => 3,
        20 => EMPTY,
        _ => 0,
    };
    let found = Album::new(shown).follow(10, 30);
    assert_eq!(lost(&found), [8, 13, 14, 20]);
    assert_eq!((found.first, found.last, found.images.len()), (0, 29, 30));
    assert!(found.path.iter().all(|row| farthest(&row.corners(), &PANEL) < 0.2));
    assert!(times(&found.path).iter().all(|number| !lost(&found).contains(number)));
}

#[test]
fn a_surface_that_goes_away_ends_the_search() {
    let mut album = Album::new(|number| if (30..100).contains(&number) { 0 } else { 2 });
    let found = album.follow(40, 200);
    assert_eq!((found.first, found.last), (30, 99));
    assert!(matches!(found.ends, [Some(End::Lost), Some(End::Lost)]), "{:?}", found.ends);
    assert_eq!(lost(&found), (9..30).chain(100..121).collect::<Vec<_>>());
    // The line can end before that.
    let found = album.follow(40, 110);
    assert_eq!((found.last, found.images.last().unwrap().image), (99, 109));
    assert!(matches!(found.ends[1], Some(End::Done)));
}

#[test]
fn an_image_that_cannot_be_read_ends_the_search() {
    let mut album = Album::new(|number| if [20, 60].contains(&number) { BROKEN } else { 0 });
    let found = album.follow(40, 80);
    assert_eq!((found.first, found.last), (21, 59));
    assert_eq!((found.images[0].image, found.images.len()), (21, 39));
    assert!(matches!(found.ends, [Some(End::Unreadable(_)), Some(End::Unreadable(_))]), "{:?}", found.ends);
    let span = Span { start: 20, first: 0, last: 79, rate: RATE };
    let refused = follow_surface(&mut album, span, PANEL, &Progress::default()).unwrap_err();
    assert!(matches!(refused, Refusal::Error(Error::BadGameFile { .. })), "{refused:?}");
}

#[test]
fn a_plain_surface_is_refused_at_once() {
    let mut album = Album::new(|_| 3);
    let span = Span { start: 40, first: 0, last: 79, rate: RATE };
    let refused = follow_surface(&mut album, span, PANEL, &Progress::default()).unwrap_err();
    assert!(matches!(refused, Refusal::Plain), "{refused:?}");
    let refused = follow_point(&mut album, span, [900.0, 500.0], &Progress::default()).unwrap_err();
    assert!(matches!(refused, Refusal::Plain), "{refused:?}");
    assert_eq!(album.asked, [40, 40]);
}

/// Images that someone cancels once some of them are read.
struct Cancelled<'a> {
    album: Album,
    left: u32,
    progress: &'a Progress,
}

impl Images for Cancelled<'_> {
    fn gray(&mut self, number: u32) -> Result<Gray<'_>> {
        self.left -= 1;
        if self.left == 0 {
            self.progress.cancel();
        }
        self.album.gray(number)
    }
}

#[test]
fn a_search_can_be_cancelled() {
    let span = Span { start: 5, first: 0, last: 9, rate: RATE };
    for left in [2, 8] {
        let progress = Progress::default();
        let mut images = Cancelled { album: Album::new(|_| 0), left, progress: &progress };
        let stopped = follow_surface(&mut images, span, PANEL, &progress).unwrap_err();
        assert!(matches!(stopped, Refusal::Error(Error::Cancelled)), "{stopped:?}");
        assert_eq!(images.left, 0, "nothing more is read");
        assert!(progress.fraction() < 1.0);
    }
    let progress = Progress::default();
    follow_surface(&mut Album::new(|_| 0), span, PANEL, &progress).unwrap();
    assert_eq!(progress.fraction(), 1.0);
}

#[test]
fn a_start_that_makes_no_sense_is_refused() {
    let mut album = Album::new(|number| if number == 7 { EMPTY } else { 0 });
    let right = Span { start: 5, first: 0, last: 9, rate: RATE };
    let [a, b, c, d] = PANEL;
    let far = |by: f64| PANEL.map(|[x, y]| [x + by, y]);
    let corners = [
        [a; 4],
        [a, c, b, d],
        [a, a, c, d],
        [a, b, [900.0, 400.0], d],
        [a, b, c, [f64::NAN, 5.0]],
        [a, b, c, [5.0, f64::INFINITY]],
        [[100.0, 100.0], [110.0, 100.0], [110.0, 110.0], [100.0, 110.0]],
        far(3000.0),
        far(-1250.0),
        far(1e9),
    ];
    let mut refused = |span: Span, corners: [[f64; 2]; 4]| {
        matches!(follow_surface(&mut album, span, corners, &Progress::default()), Err(Refusal::BadStart))
    };
    for corners in corners {
        assert!(refused(right, corners), "{corners:?}");
    }
    let spans = [
        Span { start: 10, ..right },
        Span { first: 6, ..right },
        Span { first: 9, last: 0, ..right },
        Span { last: u32::MAX, ..right },
        Span { start: 7, ..right },
        Span { rate: 0.0, ..right },
        Span { rate: -30.0, ..right },
        Span { rate: f64::NAN, ..right },
        Span { rate: f64::INFINITY, ..right },
    ];
    for span in spans {
        assert!(refused(span, PANEL), "{span:?}");
    }
    for place in [[f64::NAN, 0.0], [-500.0, 500.0], [1e300, 0.0]] {
        let found = follow_point(&mut album, right, place, &Progress::default());
        assert!(matches!(found, Err(Refusal::BadStart)), "{place:?}");
    }
}

/// Corners in all kinds of places never stop the program, and give a line that the game can show.
#[test]
fn any_corners_can_be_followed() {
    let mut album = Album::new(|number| [0, 2, 1, 3, 0][number as usize % 5]);
    let span = Span { start: 2, first: 0, last: 4, rate: RATE };
    let mut followed = 0;
    for case in 0..60 {
        let corner = |number: i64| [noise(case, number, 1) * 4000.0 - 1000.0, noise(case, number, 2) * 2400.0 - 600.0];
        let found = follow_surface(&mut album, span, [0, 1, 2, 3].map(corner), &Progress::default());
        if let Ok(found) = found {
            followed += 1;
            let surface = Surface { start: found.start, path: found.path, ..Surface::default() };
            let to = Time::of_image(5, RATE);
            let line = Line { to, text: "Words".into(), surface: Some(surface), ..Line::default() };
            assert!(line.is_right(), "{line:?}");
        }
    }
    assert!(followed > 5, "{followed}");
}

#[test]
fn a_line_has_its_images() {
    let time = |seconds: f64| Time::new(seconds).unwrap();
    let line = Line { from: time(4.071), to: time(8.142), ..Line::default() };
    let Span { start, first, last, .. } = Span::of(&line, 130, RATE);
    assert_eq!((start, first, last), (130, 122, 244));
    assert!(Time::of_image(last, RATE) < line.to && Time::of_image(last + 1, RATE) >= line.to);
    let empty = Span::of(&Line::default(), 0, RATE);
    assert_eq!((empty.first, empty.last), (0, 0));
}

/// What a search from an image would give.
fn followed<const N: usize>(start: u32, rows: &[(u32, [f64; N])], sides: [bool; 2]) -> Followed<N> {
    let path = rows.iter().map(|&(number, values)| Row { at: Time::of_image(number, RATE), values }).collect();
    let ends = sides.map(|is_searched| is_searched.then_some(End::Done));
    Followed { start: Time::of_image(start, RATE), path, images: Vec::new(), first: start, last: start, ends }
}

#[test]
fn a_point_can_be_searched_again_from_an_image() {
    let mut track = Track { turn: true, ..Track::default() };
    let rows = [(0, [0.0, 5.0, -10.0]), (10, [10.0, 5.0, 0.0]), (20, [20.0, 5.0, 40.0]), (30, [90.0, 9.0, 0.0])];
    track.renew(&followed(10, &rows, [true; 2]));
    assert_eq!((track.start, times(&track.path)), (Time::of_image(10, RATE), vec![0, 10, 20, 30]));
    track.renew(&followed(20, &[(20, [21.0, 5.0, 0.0]), (25, [25.0, 5.0, 3.0])], [false, true]));
    assert_eq!(times(&track.path), [0, 10, 20, 25]);
    assert_eq!(
        track.path[2..].iter().map(|row| row.values).collect::<Vec<_>>(),
        [[21.0, 5.0, 40.0], [25.0, 5.0, 43.0]]
    );
    assert_eq!((track.start, track.turn), (Time::of_image(10, RATE), true), "the line stays where it was written");
}

#[test]
fn a_surface_can_be_searched_again_from_a_correction() {
    let square =
        |side: f64, blur: [f64; 2]| Row::of_surface(Time::default(), corners([0.0, 0.0, side, side]), blur).values;
    let mut surface = Surface { blur: false, ..Surface::default() };
    let rows = [(0, square(400.0, [0.0; 2])), (10, square(200.0, [3.0, 0.0])), (20, square(300.0, [0.0; 2]))];
    surface.renew(&followed(0, &rows, [false, true]));
    assert_eq!((surface.path.len(), surface.path[1].values), (3, rows[1].1));
    let time = |number: u32| Time::of_image(number, RATE);
    surface.fix = vec![Row { at: time(5), values: [8.0; 8] }, Row { at: time(10), values: [4.0; 8] }];

    // From the image that was corrected: its corners are half as far from each other as at the start.
    let (at_ten, _) = surface.at(time(10));
    let again = [(10, Row::of_surface(time(10), at_ten, [0.0; 2]).values), (15, square(200.0, [2.0, 1.0]))];
    surface.renew(&followed(10, &again, [false, true]));
    assert_eq!(times(&surface.path), [0, 5, 10, 15]);
    assert_eq!((surface.start, surface.blur, surface.fix.len()), (time(0), false, 0));
    assert_eq!(surface.path[1].corners()[0], [8.0; 2], "what was added by hand is still there");
    assert_eq!(surface.at(time(10)), (at_ten, [3.0, 0.0]));
    assert_eq!(surface.path[3].values[8..], [5.0, 2.0], "in pixels of the surface at the start");
}

#[test]
fn the_corners_can_be_put_by_hand() {
    let seconds = |seconds: f64| Time::new(seconds).unwrap();
    let square = |by: f64| corners([100.0 + by, 100.0, 300.0 + by, 200.0]);
    let row = |at: f64, by: f64| Row::of_surface(seconds(at), square(by), [0.0; 2]);
    let mut surface = Surface { start: seconds(1.0), path: vec![row(1.0, 0.0), row(3.0, 20.0)], ..Surface::default() };
    surface.correct(seconds(2.0), square(16.0));
    surface.correct(seconds(2.0), square(14.0));
    assert_eq!(surface.fix.len(), 1);
    let left = |surface: &Surface, at: f64| surface.at(seconds(at)).0[0][0];
    // Nothing was added at the start, and what was added stays after the last correction.
    assert_eq!([1.0, 1.5, 2.0, 3.0].map(|at| left(&surface, at)), [100.0, 107.0, 114.0, 124.0]);
    surface.correct(seconds(3.0), square(20.0));
    assert_eq!([2.0, 2.5, 3.0].map(|at| left(&surface, at)), [114.0, 117.0, 120.0]);
}

/// Other corners of the same surface move like the first ones.
#[test]
fn the_corners_can_be_changed_where_the_line_was_written() {
    let seconds = |seconds: f64| Time::new(seconds).unwrap();
    let from = corners([100.0, 100.0, 300.0, 200.0]);
    let planes = [(1.0, 0.0), (2.0, 20.0), (3.0, 45.0)]
        .map(|(at, angle)| (at, Plane::turned(angle, [50.0, 60.0]).then(Plane::shifted([angle, 0.0]))));
    let places = |plane: &Plane, from: &[[f64; 2]; 4]| plane.places(from).unwrap().try_into().unwrap();
    let path = planes.iter().map(|(at, plane)| Row::of_surface(seconds(*at), places(plane, &from), [2.0, 0.0]));
    let mut surface = Surface { start: seconds(1.0), path: path.collect(), ..Surface::default() };
    let to = [[90.0, 95.0], [310.0, 100.0], [305.0, 220.0], [100.0, 210.0]];
    assert!(surface.accepts(&to) && !surface.accepts(&[to[1], to[0], to[2], to[3]]));
    assert!(!surface.accepts(&[to[1], to[0], to[3], to[2]]), "it would show its other side");
    let is_like =
        |surface: &Surface, at: f64, plane: &Plane| farthest(&surface.at(seconds(at)).0, &places(plane, &to)) < 1e-6;
    let (mut corrected, by_hand) = (surface.clone(), Plane::turned(90.0, [0.0; 2]));
    surface.place(to);
    assert!(planes.iter().all(|(at, plane)| is_like(&surface, *at, plane)));
    assert_eq!(surface.at(seconds(2.0)).1, [2.0, 0.0]);
    // Those that were put by hand on another image stay by hand.
    corrected.correct(seconds(2.5), places(&by_hand, &from));
    corrected.place(to);
    assert!(is_like(&corrected, 1.0, &Plane::SAME) && is_like(&corrected, 2.5, &by_hand));
    assert_eq!(corrected.fix.len(), 1);

    // One that was not searched has nothing else to move.
    let path = vec![Row::of_surface(seconds(1.0), from, [0.0; 2])];
    let mut still = Surface { start: seconds(1.0), path, ..Surface::default() };
    still.place(to);
    assert_eq!([1.0, 5.0].map(|at| still.at(seconds(at)).0), [to; 2]);
}

#[test]
fn an_image_is_made_small() {
    // Twice as large, with something else after each row.
    let (width, height, pitch) = (WIDTH * 2, HEIGHT * 2, WIDTH * 2 + 7);
    let value = |column: usize, row: usize| (column / 2 % 200 + row % 2 * 10) as u8;
    let pixels: Vec<_> = (0..height)
        .flat_map(|row| (0..pitch).map(move |column| if column < width { value(column, row) } else { 255 }))
        .collect();
    let small = Small::new(&Gray { width, height, pitch, pixels: &pixels }).unwrap();
    for place in [[0.0, 0.0], [150.5, 20.0], [639.9, 359.9]] {
        assert_eq!(small.pixel(place), Some((place[0] as usize % 200 + 5) as u8), "{place:?}");
    }
    assert_eq!([small.pixel([640.0, 5.0]), small.pixel([-0.1, 5.0]), small.pixel([f64::NAN, 5.0])], [None; 3]);
    // Any other size covers the same screen.
    for (width, height) in [(1, 1), (100, 50), (641, 361), (1920, 1080)] {
        let pixels: Vec<_> = (0..width * height).map(|at| (at % width * 200 / width) as u8).collect();
        let small = Small::new(&Gray { width, height, pitch: width, pixels: &pixels }).unwrap();
        for x in [5.0, 320.0, 635.0] {
            let wanted = x / WIDTH as f64 * 200.0;
            let pixel = f64::from(small.pixel([x, 100.0]).unwrap());
            assert!((pixel - wanted).abs() <= 200.0 / width as f64 + 1.0, "{width}: {pixel} and {wanted}");
        }
    }
    let wrong = [(0, 5, 5, 25), (5, 0, 5, 25), (5, 5, 4, 25), (5, 5, 5, 24), (usize::MAX, usize::MAX, usize::MAX, 25)];
    for (width, height, pitch, length) in wrong {
        assert!(Small::new(&Gray { width, height, pitch, pixels: &pixels[..length] }).is_none());
    }
}
