//! What is written on a key, in the outlines of the Mac's own fonts.
use super::outline::{Edge, Outline, Point};
use crate::input::keys::Key;
use crate::input::printed::printed;
use ttf_parser::{Face, OutlineBuilder};

/// Wine shows the Mac's files on this drive.
const DRIVE: &str = if cfg!(windows) { "Z:" } else { "" };
/// Heavy, as the letters of the game's own pictures; then the signs it does not have.
const FONTS: [&str; 2] = ["/System/Library/Fonts/Supplemental/Arial Bold.ttf", "/System/Library/Fonts/Apple Symbols.ttf"];

/// Nothing for a key of the number pad: many a keyboard has none.
pub fn text_of(key: Key) -> Option<String> {
    let text = match key.0 {
        0x08 => "\u{232b}",
        0x09 => "Tab",
        0x0d => "\u{21b5}",
        0x10 => "Shift",
        0x11 => "Ctrl",
        0x12 => "Alt",
        0x14 => "Caps",
        0x1b => "Esc",
        0x20 => "\u{2423}",
        0x21 => "PgUp",
        0x22 => "PgDn",
        0x23 => "End",
        0x24 => "Home",
        0x25 => "\u{2190}",
        0x26 => "\u{2191}",
        0x27 => "\u{2192}",
        0x28 => "\u{2193}",
        0x2d => "Ins",
        0x2e => "Del",
        code @ 0x70..=0x87 => return Some(format!("F{}", code - 0x6f)),
        _ => return printed(key).map(String::from),
    };
    Some(text.into())
}

pub struct Letters {
    fonts: Vec<Vec<u8>>,
}

/// A letter as it is drawn, y going down.
struct Drawn {
    outlines: Vec<Outline>,
    start: Point,
    edges: Vec<Edge>,
    begins: f64,
}

impl Drawn {
    fn point(&self, x: f32, y: f32) -> Point {
        [self.begins + f64::from(x), -f64::from(y)]
    }
}

impl OutlineBuilder for Drawn {
    fn move_to(&mut self, x: f32, y: f32) {
        self.start = self.point(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.edges.push(Edge::Line(self.point(x, y)));
    }

    fn quad_to(&mut self, control_x: f32, control_y: f32, x: f32, y: f32) {
        self.edges.push(Edge::Curve { control: self.point(control_x, control_y), to: self.point(x, y) });
    }

    /// The two fonts have none of these.
    fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, x: f32, y: f32) {
        self.line_to(x, y);
    }

    fn close(&mut self) {
        let mut edges = std::mem::take(&mut self.edges);
        if edges.last().is_some_and(|last| last.to() != self.start) {
            edges.push(Edge::Line(self.start));
        }
        if !edges.is_empty() {
            self.outlines.push(Outline::closed(self.start, edges));
        }
    }
}

impl Letters {
    pub fn read() -> std::io::Result<Self> {
        Ok(Self { fonts: FONTS.iter().map(|font| std::fs::read(format!("{DRIVE}{font}"))).collect::<Result<_, _>>()? })
    }

    /// In one row, in units of its own; nothing where one of its letters is in no font.
    pub fn outlines(&self, text: &str) -> Option<Vec<Outline>> {
        let faces: Vec<Face> = self.fonts.iter().filter_map(|font| Face::parse(font, 0).ok()).collect();
        let mut drawn = Drawn { outlines: Vec::new(), start: [0.0; 2], edges: Vec::new(), begins: 0.0 };
        for letter in text.chars() {
            let (face, glyph) = faces.iter().find_map(|face| Some((face, face.glyph_index(letter)?)))?;
            face.outline_glyph(glyph, &mut drawn)?;
            // All the letters of a text are in one font.
            drawn.begins += f64::from(face.glyph_hor_advance(glyph)?);
        }
        Some(drawn.outlines)
    }
}
