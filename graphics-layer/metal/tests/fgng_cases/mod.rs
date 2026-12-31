//! The frames the test of ps5-fgng's passes runs (`tests/gpu_fgng.rs`): scenes made here from numbers alone, and the
//! bursts of the game's own frames that a dump of the layer left on this Mac.
//!
//! A made scene is a ground (a wall, or a road under a sky) seen through a camera that pans, drives forward and
//! rolls, with things in front of it that move on their own, each with a depth, a pattern and, if asked, a shadow
//! that stays with the thing while the ground moves under it. Its picture, depth and motion agree as the game's do
//! (ng_motion.glsl: B(x) = A(x + s * m(x / s)), m in render texels from this picture back to the one before, the depth
//! reversed with metres = 0.05 / depth, 0 for the sky), and the picture's alpha carries the game's marks (ui.glsl:
//! 0, 85 or 170 on the world, 255 on its interface and on a blown-out surface).
//!
//! Nothing here calls the system's mathematics: only sums, products and quotients of floats, so the same numbers
//! come out on any system and the pictures kept from before stay comparable.

use std::path::{Path, PathBuf};

/// A frame as the test host takes it (`SeamsFgngTestFrame`'s inputs).
pub struct Frame {
    pub render: (u32, u32),
    pub display: (u32, u32),
    pub picture: Vec<u8>,
    pub depth: Vec<f32>,
    pub motion: Vec<u16>,
    pub motion_scale: (f32, f32),
    pub depth_is_plain: bool,
    pub history_is_dropped: bool,
    pub nothing_is_kept: bool,
    pub back_buffer: u8,
}

pub struct Case {
    pub name: String,
    pub frames: Vec<Frame>,
    /// A burst of the game's own frames, at the game's sizes.
    pub is_of_the_game: bool,
}

#[derive(Clone, Copy)]
pub enum Ground {
    /// Everything at one distance, in metres.
    Wall(f64),
    /// A sky above this share of the height, and below it a road that comes nearer towards the bottom.
    Road(f64),
}

#[derive(Clone, Copy)]
pub enum Shape {
    Box,
    Disc,
}

/// Something in front of the ground. Lengths are in render texels of a picture 320 wide and scale with the width.
#[derive(Clone, Copy)]
pub struct Thing {
    pub shape: Shape,
    /// Its middle in the first frame, as shares of the render size.
    pub at: (f64, f64),
    pub size: (f64, f64),
    /// Texels a frame, and by how much that grows each frame.
    pub speed: (f64, f64),
    pub gain: (f64, f64),
    /// Its distance; `None` for the ground's own at each texel (a tyre on the road: depth cannot tell them apart).
    pub metres: Option<f64>,
    pub seed: u32,
    pub alpha: u8,
    /// A dark patch on the ground that keeps its place beside the thing: its offset from the thing's middle and its size.
    pub shadow: Option<(f64, f64, f64, f64)>,
}

/// A panel of the game's interface: it stands still on the screen and is in the picture alone.
#[derive(Clone, Copy)]
pub struct Panel {
    /// Shares of the display size: left, top, right, bottom.
    pub place: (f64, f64, f64, f64),
    /// 1 hides the world; less lets it through, and the alpha lies between the world's and 255.
    pub cover: f64,
    pub seed: u32,
}

#[derive(Clone, Copy)]
pub enum BadMotion {
    NotANumber,
    Endless,
    MinusEndless,
    Huge,
}

#[derive(Clone)]
pub struct Scene {
    pub render: (u32, u32),
    pub display: (u32, u32),
    pub frames: usize,
    pub ground: Ground,
    /// The camera's pan in texels a frame, and by how much it grows each frame.
    pub pan: (f64, f64),
    pub pan_gain: (f64, f64),
    /// The picture grows by this factor a frame about its middle (driving forward); 1 for none.
    pub zoom: f64,
    /// The cosine and sine of the roll a frame; (1, 0) for none.
    pub roll: (f64, f64),
    pub things: Vec<Thing>,
    pub panels: Vec<Panel>,
    /// The light of the whole picture changes by this much from frame to frame, with nothing moving.
    pub flicker: i32,
    /// Grain that is new in every frame, up to this much either way.
    pub grain: i32,
    /// The sky's motion is written as none, whatever the camera does.
    pub sky_has_no_motion: bool,
    /// Patches of the motion that hold no number: left, top, right, bottom as shares of the render size.
    pub bad_motion: Vec<((f64, f64, f64, f64), BadMotion)>,
    pub motion_scale: (f32, f32),
    pub depth_is_plain: bool,
    pub ground_seed: u32,
}

impl Scene {
    pub fn new() -> Self {
        Scene {
            render: (320, 180),
            display: (608, 342),
            frames: 4,
            ground: Ground::Road(0.38),
            pan: (0.0, 0.0),
            pan_gain: (0.0, 0.0),
            zoom: 1.0,
            roll: (1.0, 0.0),
            things: Vec::new(),
            panels: Vec::new(),
            flicker: 0,
            grain: 0,
            sky_has_no_motion: false,
            bad_motion: Vec::new(),
            motion_scale: (1.0, 1.0),
            depth_is_plain: false,
            ground_seed: 7,
        }
    }
}

pub fn thing(shape: Shape, at: (f64, f64), size: (f64, f64), speed: (f64, f64), metres: f64, seed: u32) -> Thing {
    Thing { shape, at, size, speed, gain: (0.0, 0.0), metres: Some(metres), seed, alpha: [0, 85, 170][seed as usize % 3], shadow: None }
}

fn mixed(mut value: u32) -> u32 {
    value ^= value >> 16;
    value = value.wrapping_mul(0x7feb_352d);
    value ^= value >> 15;
    value = value.wrapping_mul(0x846c_a68b);
    value ^ (value >> 16)
}

fn hash(x: i64, y: i64, seed: u32) -> u32 {
    mixed(mixed(x as u32 ^ seed.wrapping_mul(0x9e37_79b9)).wrapping_add(y as u32).wrapping_add(seed))
}

/// A pattern with large patches, stripes and fine grain: something for every rule that looks at structure.
fn pattern(u: f64, v: f64, seed: u32) -> [i32; 3] {
    let (x, y) = (u.floor() as i64, v.floor() as i64);
    let patch = hash(x.div_euclid(14), y.div_euclid(14), seed);
    let fine = hash(x.div_euclid(2), y.div_euclid(2), seed ^ 0x51ed) & 31;
    let stripe = if x.div_euclid(3).rem_euclid(7) == 0 || y.div_euclid(5).rem_euclid(9) == 0 { 46 } else { 0 };
    let dark = if patch >> 28 == 0 { 3 } else { 1 };
    [0u32, 8, 16].map(|shift| (40 + ((patch >> shift) & 127) as i32 + fine as i32 - 16 + stripe) / dark)
}

fn half(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    let mantissa = bits & 0x7f_ffff;
    if (bits >> 23) & 0xff == 255 {
        return sign | 0x7c00 | if mantissa != 0 { 0x200 } else { 0 };
    }
    if exponent >= 31 {
        return sign | 0x7c00;
    }
    if exponent < -10 {
        return sign;
    }
    let (kept, shift) = if exponent <= 0 { (mantissa | 0x80_0000, 14 - exponent) } else { (mantissa, 13) };
    let (whole, rest, middle) = (kept >> shift, kept & ((1 << shift) - 1), 1u32 << (shift - 1));
    let up = rest > middle || (rest == middle && whole & 1 == 1);
    let base = if exponent <= 0 { 0 } else { (exponent as u32) << 10 };
    sign | (base + whole + u32::from(up)) as u16
}

/// The camera of a frame: a place on the screen (render texels) to its place on the ground, `m (x - middle) + at`.
#[derive(Clone, Copy)]
struct Camera {
    m: [f64; 4],
    at: (f64, f64),
}

struct Made<'a> {
    scene: &'a Scene,
    unit: f64,
    middle: (f64, f64),
    /// Of the frame before the first, then of every frame.
    cameras: Vec<Camera>,
}

struct Seen {
    /// The thing in front, or the ground.
    thing: Option<usize>,
    ground: (f64, f64),
}

impl<'a> Made<'a> {
    fn of(scene: &'a Scene) -> Self {
        let unit = f64::from(scene.render.0) / 320.0;
        let middle = (f64::from(scene.render.0) / 2.0, f64::from(scene.render.1) / 2.0);
        let (cos, sin) = scene.roll;
        let step = [cos / scene.zoom, sin / scene.zoom, -sin / scene.zoom, cos / scene.zoom];
        let mut camera = Camera { m: [1.0, 0.0, 0.0, 1.0], at: middle };
        let mut cameras = vec![camera];
        for frame in 0..scene.frames {
            let m = camera.m;
            camera.m = [m[0] * step[0] + m[1] * step[2], m[0] * step[1] + m[1] * step[3], m[2] * step[0] + m[3] * step[2], m[2] * step[1] + m[3] * step[3]];
            camera.at.0 += (scene.pan.0 + scene.pan_gain.0 * frame as f64) * unit;
            camera.at.1 += (scene.pan.1 + scene.pan_gain.1 * frame as f64) * unit;
            cameras.push(camera);
        }
        Made { scene, unit, middle, cameras }
    }

    fn camera(&self, frame: isize) -> Camera {
        self.cameras[(frame + 1) as usize]
    }

    fn ground_at(&self, frame: isize, x: f64, y: f64) -> (f64, f64) {
        let camera = self.camera(frame);
        let (dx, dy) = (x - self.middle.0, y - self.middle.1);
        (camera.m[0] * dx + camera.m[1] * dy + camera.at.0, camera.m[2] * dx + camera.m[3] * dy + camera.at.1)
    }

    fn screen_of(&self, frame: isize, ground: (f64, f64)) -> (f64, f64) {
        let camera = self.camera(frame);
        let m = camera.m;
        let size = m[0] * m[3] - m[1] * m[2];
        let (dx, dy) = (ground.0 - camera.at.0, ground.1 - camera.at.1);
        ((m[3] * dx - m[1] * dy) / size + self.middle.0, (m[0] * dy - m[2] * dx) / size + self.middle.1)
    }

    fn middle_of(&self, thing: &Thing, frame: isize) -> (f64, f64) {
        let n = frame as f64;
        let run = n * (n - 1.0) / 2.0;
        (
            thing.at.0 * f64::from(self.scene.render.0) + (thing.speed.0 * n + thing.gain.0 * run) * self.unit,
            thing.at.1 * f64::from(self.scene.render.1) + (thing.speed.1 * n + thing.gain.1 * run) * self.unit,
        )
    }

    fn covers(&self, shape: Shape, middle: (f64, f64), size: (f64, f64), x: f64, y: f64) -> bool {
        let (dx, dy) = ((x - middle.0) / (size.0 * self.unit / 2.0), (y - middle.1) / (size.1 * self.unit / 2.0));
        match shape {
            Shape::Box => dx.abs() <= 1.0 && dy.abs() <= 1.0,
            Shape::Disc => dx * dx + dy * dy <= 1.0,
        }
    }

    /// What is seen at a place of the screen: the last of the things that covers it, as they are listed back to front.
    fn seen(&self, frame: isize, x: f64, y: f64) -> Seen {
        let thing = self.scene.things.iter().rposition(|thing| self.covers(thing.shape, self.middle_of(thing, frame), thing.size, x, y));
        Seen { thing, ground: self.ground_at(frame, x, y) }
    }

    fn metres_of_the_ground(&self, y: f64) -> Option<f64> {
        match self.scene.ground {
            Ground::Wall(metres) => Some(metres),
            Ground::Road(horizon) => {
                let (height, line) = (f64::from(self.scene.render.1), horizon * f64::from(self.scene.render.1));
                (y >= line).then(|| 3.0 * (height - line) / (y - line + 0.5))
            }
        }
    }

    fn depth(&self, frame: isize, x: f64, y: f64) -> f32 {
        let seen = self.seen(frame, x, y);
        let metres = seen.thing.and_then(|at| self.scene.things[at].metres).or_else(|| self.metres_of_the_ground(y));
        metres.map_or(0.0, |metres| (0.05 / metres) as f32)
    }

    fn motion(&self, frame: isize, x: f64, y: f64) -> (f32, f32) {
        let seen = self.seen(frame, x, y);
        if let Some(at) = seen.thing {
            let thing = &self.scene.things[at];
            let (now, before) = (self.middle_of(thing, frame), self.middle_of(thing, frame - 1));
            return ((before.0 - now.0) as f32, (before.1 - now.1) as f32);
        }
        if self.scene.sky_has_no_motion && self.metres_of_the_ground(y).is_none() {
            return (0.0, 0.0);
        }
        let before = self.screen_of(frame - 1, seen.ground);
        ((before.0 - x) as f32, (before.1 - y) as f32)
    }

    /// The colour and the game's mark of the world at a place of the screen.
    fn world(&self, frame: isize, x: f64, y: f64) -> ([i32; 3], i32) {
        let seen = self.seen(frame, x, y);
        if let Some(at) = seen.thing {
            let thing = &self.scene.things[at];
            let middle = self.middle_of(thing, frame);
            return (pattern((x - middle.0) / self.unit, (y - middle.1) / self.unit, thing.seed), i32::from(thing.alpha));
        }
        let (u, v) = (seen.ground.0 / self.unit, seen.ground.1 / self.unit);
        let seed = self.scene.ground_seed;
        let mut colour = pattern(u, v, seed);
        let patch = hash((u.floor() as i64).div_euclid(28), (v.floor() as i64).div_euclid(28), seed ^ 0xa1fa);
        let mut alpha = [0, 85, 170][patch as usize % 3];
        if self.metres_of_the_ground(y).is_none() {
            // The sky: paler, and blown out in places, which the game marks as it marks its interface.
            colour = colour.map(|part| 150 + part / 3);
            if patch >> 8 & 7 == 0 {
                (colour, alpha) = ([255, 255, 250], 255);
            }
        }
        let shaded = self.scene.things.iter().any(|thing| {
            thing.shadow.is_some_and(|(dx, dy, w, h)| {
                let middle = self.middle_of(thing, frame);
                self.covers(Shape::Disc, (middle.0 + dx * self.unit, middle.1 + dy * self.unit), (w, h), x, y)
            })
        });
        if shaded {
            colour = colour.map(|part| part * 2 / 5);
        }
        (colour, alpha)
    }

    fn frame(&self, frame: usize) -> Frame {
        let scene = self.scene;
        let (render, display) = (scene.render, scene.display);
        let at = frame as isize;
        let mut depth = Vec::with_capacity((render.0 * render.1) as usize);
        let mut motion = Vec::with_capacity((render.0 * render.1 * 2) as usize);
        for y in 0..render.1 {
            for x in 0..render.0 {
                let (cx, cy) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
                depth.push(self.depth(at, cx, cy));
                let (fx, fy) = (cx / f64::from(render.0), cy / f64::from(render.1));
                let bad = scene.bad_motion.iter().find(|(place, _)| fx >= place.0 && fy >= place.1 && fx < place.2 && fy < place.3);
                match bad {
                    Some((_, BadMotion::NotANumber)) => motion.extend([0x7e00, 0x7e00]),
                    Some((_, BadMotion::Endless)) => motion.extend([0x7c00, 0x3c00]),
                    Some((_, BadMotion::MinusEndless)) => motion.extend([0x3c00, 0xfc00]),
                    Some((_, BadMotion::Huge)) => motion.extend([half(-30000.0), half(61000.0)]),
                    None => {
                        let (mx, my) = self.motion(at, cx, cy);
                        motion.extend([half(mx / scene.motion_scale.0), half(my / scene.motion_scale.1)]);
                    }
                }
            }
        }
        let mut picture = Vec::with_capacity((display.0 * display.1 * 4) as usize);
        let light = scene.flicker * (frame as i32 % 3 - 1);
        for y in 0..display.1 {
            for x in 0..display.0 {
                let (fx, fy) = ((f64::from(x) + 0.5) / f64::from(display.0), (f64::from(y) + 0.5) / f64::from(display.1));
                let (mut colour, mut alpha) = self.world(at, fx * f64::from(render.0), fy * f64::from(render.1));
                if scene.grain > 0 {
                    let noise = hash(i64::from(x), i64::from(y), 0xbeef ^ frame as u32);
                    colour = [0, 1, 2].map(|part| colour[part] + ((noise >> (8 * part)) & 255) as i32 % (2 * scene.grain + 1) - scene.grain);
                }
                colour = colour.map(|part| part + light);
                for panel in &scene.panels {
                    let place = panel.place;
                    if fx < place.0 || fy < place.1 || fx >= place.2 || fy >= place.3 {
                        continue;
                    }
                    // Writing on a plate: bright strokes two pixels thick on a dark ground.
                    let stroke = hash(i64::from(x / 2), i64::from(y / 6), panel.seed) & 3 == 0 && y % 6 < 4;
                    let own = if stroke { [235, 235, 225] } else { [30 + (panel.seed & 31) as i32, 34, 44] };
                    let through = 1.0 - panel.cover;
                    colour = [0, 1, 2].map(|part| (panel.cover * f64::from(own[part]) + through * f64::from(colour[part]) + 0.5).floor() as i32);
                    alpha = (panel.cover * 255.0 + through * f64::from(alpha) + 0.5).floor() as i32;
                }
                picture.extend(colour.map(|part| part.clamp(0, 255) as u8));
                picture.push(alpha.clamp(0, 255) as u8);
            }
        }
        Frame {
            render,
            display,
            picture,
            depth,
            motion,
            motion_scale: scene.motion_scale,
            depth_is_plain: scene.depth_is_plain,
            history_is_dropped: false,
            nothing_is_kept: false,
            back_buffer: (frame % 2) as u8,
        }
    }
}

pub fn frames_of(scene: &Scene) -> Vec<Frame> {
    let made = Made::of(scene);
    (0..scene.frames).map(|frame| made.frame(frame)).collect()
}

fn case(name: &str, scene: Scene) -> Case {
    Case { name: name.to_string(), frames: frames_of(&scene), is_of_the_game: false }
}

/// The car one follows: it keeps its place on the screen while the road runs under it, and so does its shadow.
fn followed_car() -> Vec<Thing> {
    let mut car = thing(Shape::Box, (0.5, 0.74), (74.0, 40.0), (0.0, 0.0), 6.0, 31);
    car.shadow = Some((6.0, 22.0, 104.0, 26.0));
    let cabin = thing(Shape::Box, (0.5, 0.66), (52.0, 22.0), (0.0, 0.0), 6.5, 32);
    vec![car, cabin]
}

/// Many small things, each with a place, a speed and a distance of its own: where they cross, the nearest must win.
fn swarm(count: u32, seed: u32) -> Vec<Thing> {
    (0..count)
        .map(|at| {
            let h = |salt: u32| f64::from(hash(i64::from(at), i64::from(salt), seed) & 0xffff) / 65536.0;
            let shape = if at % 3 == 0 { Shape::Disc } else { Shape::Box };
            thing(shape, (h(1), h(2)), (4.0 + 26.0 * h(3), 4.0 + 20.0 * h(4)), (40.0 * h(5) - 20.0, 24.0 * h(6) - 12.0), 2.0 + 80.0 * h(7), 100 + at)
        })
        .collect()
}

/// Every made scene of the test, by name.
pub fn made_cases() -> Vec<Case> {
    let mut cases = Vec::new();
    let mut add = |name: &str, change: &dyn Fn(&mut Scene)| {
        let mut scene = Scene::new();
        change(&mut scene);
        cases.push(case(name, scene));
    };

    // The camera alone.
    add("still", &|_| {});
    add("still-flicker", &|s| (s.flicker, s.grain) = (9, 2));
    add("still-wall-grain", &|s| (s.ground, s.grain) = (Ground::Wall(20.0), 5));
    add("pan-slow", &|s| s.pan = (1.25, 0.0));
    add("pan-slanted", &|s| s.pan = (-3.5, 2.25));
    add("pan-fast", &|s| s.pan = (41.0, 0.0));
    add("pan-fast-up", &|s| s.pan = (0.0, -37.0));
    add("pan-past-half-a-screen", &|s| s.pan = (-190.0, 12.0));
    add("pan-that-speeds-up", &|s| (s.pan, s.pan_gain) = ((2.0, 0.5), (9.0, -1.5)));
    add("pan-with-a-still-sky", &|s| (s.pan, s.sky_has_no_motion) = ((17.0, 0.0), true));
    add("drive-forward", &|s| s.zoom = 1.06);
    add("drive-fast", &|s| (s.zoom, s.pan) = (1.19, (6.0, 0.0)));
    add("drive-back", &|s| s.zoom = 0.93);
    add("roll", &|s| s.roll = (0.999_200_1, 0.039_989_3));
    add("roll-and-drive-on-a-wall", &|s| (s.roll, s.zoom, s.ground) = ((0.999_800_0, -0.019_998_7), 1.04, Ground::Wall(12.0)));

    // Things in front of the ground.
    add("car-followed", &|s| (s.zoom, s.things) = (1.07, followed_car()));
    add("car-followed-in-a-bend", &|s| (s.zoom, s.pan, s.things, s.grain) = (1.05, (14.0, 0.0), followed_car(), 1));
    add("car-followed-fast", &|s| (s.zoom, s.pan, s.things) = (1.16, (-5.0, 1.0), followed_car()));
    add("car-followed-on-a-wall", &|s| (s.ground, s.pan, s.things) = (Ground::Wall(9.0), (0.0, 23.0), followed_car()));
    add("things-cross-a-still-ground", &|s| {
        s.things = vec![
            thing(Shape::Box, (0.2, 0.5), (60.0, 80.0), (13.0, 0.0), 30.0, 41),
            thing(Shape::Disc, (0.8, 0.45), (70.0, 70.0), (-22.0, 3.0), 12.0, 42),
            thing(Shape::Box, (0.5, 0.2), (40.0, 30.0), (0.0, 17.0), 5.0, 43),
            thing(Shape::Disc, (0.55, 0.8), (36.0, 36.0), (-6.5, -9.25), 3.0, 44),
        ];
    });
    add("things-cross-a-pan", &|s| {
        s.pan = (-11.0, 0.0);
        s.things = vec![
            thing(Shape::Box, (0.3, 0.6), (90.0, 50.0), (9.0, 0.0), 25.0, 51),
            thing(Shape::Disc, (0.7, 0.5), (50.0, 90.0), (-15.0, -2.0), 8.0, 52),
            thing(Shape::Box, (0.5, 0.55), (30.0, 100.0), (2.5, 0.5), 4.0, 53),
        ];
    });
    add("things-that-speed-up", &|s| {
        let mut one = thing(Shape::Box, (0.15, 0.4), (50.0, 44.0), (3.0, 0.0), 10.0, 61);
        one.gain = (11.0, 2.0);
        let mut other = thing(Shape::Disc, (0.85, 0.7), (44.0, 44.0), (-30.0, 0.0), 7.0, 62);
        other.gain = (9.0, -3.0);
        (s.pan, s.things) = ((4.0, 0.0), vec![one, other]);
    });
    add("thin-things", &|s| {
        s.pan = (7.0, 0.0);
        s.things = (0..9)
            .map(|at| {
                let n = f64::from(at);
                let size = if at % 2 == 0 { (1.0 + n / 4.0, 150.0) } else { (130.0, 1.0 + n / 5.0) };
                thing(Shape::Box, (0.08 + 0.105 * n, 0.3 + 0.05 * n), size, (-19.0 + 5.0 * n, 6.0 - 2.0 * n), 4.0 + 9.0 * n, 70 + at)
            })
            .collect();
    });
    add("thing-as-far-as-the-road", &|s| {
        let mut tyre = thing(Shape::Disc, (0.4, 0.8), (46.0, 46.0), (16.0, 0.0), 0.0, 81);
        tyre.metres = None;
        let mut plate = thing(Shape::Box, (0.7, 0.62), (80.0, 24.0), (-9.0, 4.0), 0.0, 82);
        plate.metres = None;
        (s.pan, s.things) = ((0.0, 5.0), vec![tyre, plate]);
    });
    add("swarm", &|s| s.things = swarm(70, 5));
    add("swarm-in-a-fast-pan", &|s| (s.pan, s.things, s.ground) = ((33.0, -8.0), swarm(48, 9), Ground::Wall(60.0)));
    add("wall-of-one-depth-two-ways", &|s| {
        // Two sheets as far away as the wall move against each other: equal keys land on the same cells.
        s.ground = Ground::Wall(15.0);
        s.things = vec![
            thing(Shape::Box, (0.25, 0.5), (150.0, 170.0), (12.0, 0.0), 15.0, 91),
            thing(Shape::Box, (0.75, 0.5), (150.0, 170.0), (-12.0, 0.0), 15.0, 92),
        ];
    });
    add("things-leave-by-every-edge", &|s| {
        s.pan = (0.0, 9.0);
        s.things = vec![
            thing(Shape::Box, (0.04, 0.5), (40.0, 60.0), (-14.0, 0.0), 9.0, 201),
            thing(Shape::Box, (0.96, 0.4), (40.0, 60.0), (14.0, 0.0), 9.0, 202),
            thing(Shape::Disc, (0.5, 0.05), (60.0, 30.0), (0.0, -10.0), 9.0, 203),
            thing(Shape::Disc, (0.4, 0.96), (60.0, 30.0), (0.0, 10.0), 9.0, 204),
            thing(Shape::Box, (-0.1, 0.75), (50.0, 30.0), (21.0, 0.0), 5.0, 205),
            thing(Shape::Box, (1.1, 0.2), (50.0, 30.0), (-21.0, 0.0), 5.0, 206),
        ];
    });

    // The places and marks of the game's interface, which its rules look at whatever the picture is.
    add("corners-of-the-interface", &|s| {
        s.pan = (19.0, 0.0);
        s.things = vec![
            thing(Shape::Box, (0.3, 0.06), (70.0, 16.0), (-8.0, 0.0), 6.0, 211),
            thing(Shape::Disc, (0.7, 0.09), (30.0, 22.0), (12.0, 1.0), 4.0, 212),
            thing(Shape::Box, (0.1, 0.86), (44.0, 36.0), (5.0, -3.0), 5.0, 213),
            thing(Shape::Disc, (0.17, 0.8), (20.0, 20.0), (-9.0, 2.0), 3.0, 214),
        ];
    });
    add("panels-over-a-pan", &|s| {
        s.pan = (-13.0, 3.0);
        s.panels = vec![
            Panel { place: (0.03, 0.76, 0.2, 0.97), cover: 1.0, seed: 301 },
            Panel { place: (0.3, 0.02, 0.7, 0.07), cover: 1.0, seed: 302 },
            Panel { place: (0.72, 0.4, 0.95, 0.62), cover: 0.55, seed: 303 },
            Panel { place: (0.44, 0.46, 0.56, 0.5), cover: 1.0, seed: 304 },
            Panel { place: (0.6, 0.8, 0.9, 0.84), cover: 0.25, seed: 305 },
        ];
    });
    add("panels-over-a-drive", &|s| {
        (s.zoom, s.things, s.grain) = (1.08, followed_car(), 1);
        s.panels = vec![
            Panel { place: (0.02, 0.74, 0.21, 0.98), cover: 0.8, seed: 311 },
            Panel { place: (0.4, 0.03, 0.6, 0.06), cover: 1.0, seed: 312 },
            Panel { place: (0.8, 0.88, 0.98, 0.97), cover: 1.0, seed: 313 },
        ];
    });
    add("marks-of-255-in-the-world", &|s| {
        let mut bright = thing(Shape::Box, (0.3, 0.5), (90.0, 60.0), (10.0, 0.0), 14.0, 321);
        bright.alpha = 255;
        let mut between = thing(Shape::Disc, (0.7, 0.6), (70.0, 70.0), (-7.0, 0.0), 7.0, 322);
        between.alpha = 128;
        (s.pan, s.things) = ((5.0, -4.0), vec![bright, between]);
    });

    // Motion that is no number, and motion in other units.
    add("motion-that-is-no-number", &|s| {
        s.pan = (8.0, 0.0);
        s.things = vec![thing(Shape::Disc, (0.5, 0.5), (80.0, 80.0), (-10.0, 0.0), 6.0, 331)];
        s.bad_motion = vec![
            ((0.1, 0.1, 0.25, 0.3), BadMotion::NotANumber),
            ((0.6, 0.15, 0.8, 0.35), BadMotion::Endless),
            ((0.2, 0.6, 0.35, 0.9), BadMotion::MinusEndless),
            ((0.45, 0.4, 0.55, 0.6), BadMotion::Huge),
            ((0.0, 0.0, 0.01, 1.0), BadMotion::NotANumber),
        ];
    });
    add("motion-in-other-units", &|s| {
        (s.pan, s.zoom, s.motion_scale) = ((6.0, -2.0), 1.03, (-2.0, 0.25));
        s.things = vec![thing(Shape::Box, (0.4, 0.6), (60.0, 50.0), (9.0, 2.0), 6.0, 341)];
    });
    add("depth-in-a-plain-texture", &|s| (s.zoom, s.things, s.depth_is_plain) = (1.05, followed_car(), true));

    // Other sizes: tiny, odd, as large as the picture, not the picture's shape, upright.
    for (name, render, display) in [
        ("size-tiny", (17, 9), (33, 18)),
        ("size-odd", (333, 187), (641, 361)),
        ("size-of-the-picture", (256, 144), (256, 144)),
        ("size-three-times", (160, 90), (480, 270)),
        ("size-upright", (135, 240), (243, 432)),
        ("size-of-another-shape", (300, 200), (608, 342)),
        ("size-one-past-a-group", (321, 177), (609, 337)),
    ] {
        add(name, &|s| {
            (s.render, s.display, s.zoom, s.pan) = (render, display, 1.05, (7.0, -2.0));
            s.things = followed_car();
            s.things.extend(swarm(12, 17));
        });
    }

    // What joins a frame to the one before.
    let mut drive = Scene::new();
    (drive.frames, drive.zoom, drive.pan, drive.things) = (7, 1.05, (5.0, 0.0), followed_car());
    drive.things.extend(swarm(10, 23));
    let mut frames = frames_of(&drive);
    frames[3].nothing_is_kept = true;
    cases.push(Case { name: "history-a-frame-without-an-upscale".into(), frames, is_of_the_game: false });
    let mut frames = frames_of(&drive);
    frames[3].history_is_dropped = true;
    cases.push(Case { name: "history-dropped-by-the-game".into(), frames, is_of_the_game: false });
    let mut frames = frames_of(&drive);
    for (frame, back_buffer) in frames.iter_mut().zip([0, 0, 0, 0, 1, 1, 0]) {
        frame.back_buffer = back_buffer;
    }
    cases.push(Case { name: "history-the-same-back-buffer-twice".into(), frames, is_of_the_game: false });
    let mut smaller = drive.clone();
    (smaller.render, smaller.display) = ((240, 135), (480, 270));
    let mut frames = frames_of(&drive);
    for (at, frame) in frames_of(&smaller).into_iter().enumerate() {
        if (2..5).contains(&at) {
            frames[at] = frame;
        }
    }
    cases.push(Case { name: "history-the-resolution-changes".into(), frames, is_of_the_game: false });
    let mut long = drive.clone();
    (long.frames, long.render, long.display, long.zoom) = (38, (96, 54), (182, 103), 1.02);
    cases.push(case("history-more-frames-than-the-ring", long));
    cases
}

fn number_after(text: &str, key: &str) -> Option<f64> {
    let from = text.find(&format!("\"{key}\": "))? + key.len() + 4;
    let rest = &text[from..];
    rest[..rest.find([',', '}']).unwrap_or(rest.len())].trim().parse().ok()
}

fn frame_of_a_dump(folder: &Path, present: u64, back_buffer: u8) -> Option<Frame> {
    let said = std::fs::read_to_string(folder.join(format!("{present}.json"))).ok()?;
    let number = |key: &str| number_after(&said, key);
    // The 8-bit picture the passes are made for, a depth of floats, a motion of two half floats.
    if number("colour_format")? != 70.0 || number("depth_bytes_of_a_texel")? != 4.0 || number("motion_format")? != 65.0 {
        return None;
    }
    let render = (number("depth_width")? as u32, number("depth_height")? as u32);
    let display = (number("width")? as u32, number("height")? as u32);
    let plane = |kind: &str, bytes: u32| std::fs::read(folder.join(format!("{present}-{kind}.raw"))).ok().filter(|read| read.len() == bytes as usize);
    let picture = plane("colour", display.0 * display.1 * 4)?;
    let depth = plane("depth", render.0 * render.1 * 4)?;
    let motion = plane("motion", render.0 * render.1 * 4)?;
    Some(Frame {
        render,
        display,
        picture,
        depth: depth.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect(),
        motion: motion.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect(),
        motion_scale: (number("motion_scale_x")? as f32, number("motion_scale_y")? as f32),
        depth_is_plain: false,
        history_is_dropped: number("history_is_dropped")? != 0.0,
        nothing_is_kept: false,
        back_buffer,
    })
}

/// The bursts of the game's frames under `local` (the repository's folder of what is not in it), each a run of
/// presents in a row, by name; the frames are read when the case is asked for.
pub fn bursts_of_the_game(local: &Path) -> Vec<(String, PathBuf, Vec<u64>)> {
    let mut folders: Vec<PathBuf> = Vec::new();
    for (under, inside) in [("recordings/host-runs", "dump"), ("tools/work/ane/runs", "")] {
        let Ok(listed) = std::fs::read_dir(local.join(under)) else { continue };
        folders.extend(listed.flatten().map(|entry| entry.path().join(inside)).filter(|folder| folder.is_dir()));
    }
    folders.sort();
    let mut bursts = Vec::new();
    for folder in folders {
        let Ok(listed) = std::fs::read_dir(&folder) else { continue };
        let mut presents: Vec<u64> = listed.flatten().filter_map(|entry| entry.file_name().to_str()?.strip_suffix(".json")?.parse().ok()).collect();
        presents.sort_unstable();
        let run = folder.strip_prefix(local).unwrap_or(&folder).iter().filter_map(|part| part.to_str()).filter(|part| !["recordings", "host-runs", "dump", "tools", "work", "runs"].contains(part)).collect::<Vec<_>>().join("-");
        let mut burst: Vec<u64> = Vec::new();
        for present in presents.into_iter().chain([u64::MAX]) {
            if burst.last().is_some_and(|last| last + 1 != present) {
                if burst.len() >= 2 {
                    bursts.push((format!("game-{run}-{}", burst[0]), folder.clone(), std::mem::take(&mut burst)));
                }
                burst.clear();
            }
            burst.push(present);
        }
    }
    bursts
}

/// The frames of a burst, or nothing where a plane is missing or of a format the passes are not made for.
pub fn case_of_a_burst(name: &str, folder: &Path, presents: &[u64]) -> Option<Case> {
    let frames: Option<Vec<Frame>> = presents.iter().enumerate().map(|(at, present)| frame_of_a_dump(folder, *present, (at % 2) as u8)).collect();
    Some(Case { name: name.to_string(), frames: frames?, is_of_the_game: true })
}
