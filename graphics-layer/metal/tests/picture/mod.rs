//! Pictures of the small targets of the GPU tests: the pixels a pass must leave, and the areas
//! its draws cover.
use graphics_layer_metal::render_pass::{ScissorRectangle, Viewport};

/// The side of every target, in pixels.
pub const SIDE: u32 = 16;
pub const PIXEL_COUNT: usize = (SIDE * SIDE) as usize;

pub type Pixel = [u8; 4];
pub const BLACK: Pixel = [0, 0, 0, 255];
pub const RED: Pixel = [255, 0, 0, 255];
pub const GREEN: Pixel = [0, 255, 0, 255];
pub const BLUE: Pixel = [0, 0, 255, 255];
pub const WHITE: Pixel = [255, 255, 255, 255];
pub const YELLOW: Pixel = [255, 255, 0, 255];
pub const CYAN: Pixel = [0, 255, 255, 255];

pub fn as_floats(pixel: Pixel) -> [f32; 4] {
    pixel.map(|channel| f32::from(channel) / 255.0)
}

pub fn as_doubles(pixel: Pixel) -> [f64; 4] {
    pixel.map(|channel| f64::from(channel) / 255.0)
}

/// An area of a target in pixels, from the top left corner.
#[derive(Clone, Copy)]
pub struct Area {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

pub const WHOLE: Area = Area {
    x: 0,
    y: 0,
    width: SIDE,
    height: SIDE,
};
pub const LEFT_HALF: Area = Area {
    x: 0,
    y: 0,
    width: SIDE / 2,
    height: SIDE,
};
pub const TOP_HALF: Area = Area {
    x: 0,
    y: 0,
    width: SIDE,
    height: SIDE / 2,
};
pub const RIGHT_HALF: Area = Area {
    x: SIDE / 2,
    y: 0,
    width: SIDE / 2,
    height: SIDE,
};

impl Area {
    /// The corners in the order of a triangle strip, as the vertex shader takes them: x from
    /// -1 at the left to 1 at the right, y from 1 at the top to -1 at the bottom. The corners lie
    /// between pixels, so that which pixels the rectangle covers is beyond doubt.
    pub fn strip_corners(self) -> [[f32; 2]; 4] {
        let across = |pixels: u32| pixels as f32 * 2.0 / SIDE as f32 - 1.0;
        let down = |pixels: u32| 1.0 - pixels as f32 * 2.0 / SIDE as f32;
        let (left, right) = (across(self.x), across(self.x + self.width));
        let (top, bottom) = (down(self.y), down(self.y + self.height));
        [[left, top], [right, top], [left, bottom], [right, bottom]]
    }

    pub fn scissor(self) -> ScissorRectangle {
        ScissorRectangle {
            origin: [self.x, self.y],
            size: [self.width, self.height],
        }
    }

    pub fn viewport(self) -> Viewport {
        Viewport {
            origin: [f64::from(self.x), f64::from(self.y)],
            size: [f64::from(self.width), f64::from(self.height)],
            nearest_depth: 0.0,
            farthest_depth: 1.0,
        }
    }
}

/// How far the vertex shader's `offset` moves a rectangle for this many pixels to the right
/// and down.
pub fn offset_by_pixels(right: i32, down: i32) -> [f32; 2] {
    [right as f32 * 2.0 / SIDE as f32, -(down as f32) * 2.0 / SIDE as f32]
}

/// The picture a target must hold.
#[derive(Clone, PartialEq)]
pub struct Picture {
    pub pixels: Vec<Pixel>,
}

impl Picture {
    pub fn of_one_colour(colour: Pixel) -> Self {
        Self {
            pixels: vec![colour; PIXEL_COUNT],
        }
    }

    pub fn with(mut self, area: Area, colour: Pixel) -> Self {
        for y in area.y..area.y + area.height {
            for x in area.x..area.x + area.width {
                self.pixels[(y * SIDE + x) as usize] = colour;
            }
        }
        self
    }

    pub fn at(&self, x: u32, y: u32) -> Pixel {
        self.pixels[(y * SIDE + x) as usize]
    }

    /// The rows of the picture, a letter a pixel, for a failed comparison.
    pub fn drawn(&self) -> String {
        let letter = |pixel: &Pixel| match *pixel {
            BLACK => 'k',
            RED => 'r',
            GREEN => 'g',
            BLUE => 'b',
            WHITE => 'w',
            YELLOW => 'y',
            CYAN => 'c',
            [0, 0, 0, 0] => '.',
            _ => '?',
        };
        let rows: Vec<String> = self
            .pixels
            .chunks(SIDE as usize)
            .map(|row| row.iter().map(letter).collect())
            .collect();
        rows.join("\n")
    }
}
