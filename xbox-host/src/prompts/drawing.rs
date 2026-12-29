//! The picture of a prompt: white key caps with black letters, or mice, one or several in the
//! square of 1280 twips that the game's own pictures have.
use super::letters::{Letters, text_of};
use super::mouse_picture::{self, Part};
use super::outline::{Bounds, Outline, Point, bounds, rounded};
use super::shape::{Colour, shape};
use super::signs::{Control, Sign, Signs, Way};
use crate::input::keys::Key;

const WHITE: Colour = [0xff; 4];
const BLACK: Colour = [0, 0, 0, 0xff];
/// The pink of the game's own signs on the screen.
const LIT: Colour = [0xff, 0x3e, 0xa5, 0xff];

/// From the back to the front.
#[derive(Clone, Debug, Default)]
pub struct Layers {
    pub white: Vec<Outline>,
    /// With holes, through which the white is seen.
    pub black: Vec<Outline>,
    pub lit: Vec<Outline>,
    /// The white where there is no black.
    pub white_alone: Vec<Outline>,
}

impl Layers {
    pub fn moved(&self, place: impl Fn(Point) -> Point) -> Self {
        let all = |outlines: &[Outline]| outlines.iter().map(|outline| outline.moved(&place)).collect();
        Self { white: all(&self.white), black: all(&self.black), lit: all(&self.lit), white_alone: all(&self.white_alone) }
    }

    fn add(&mut self, other: Self) {
        self.white.extend(other.white);
        self.black.extend(other.black);
        self.lit.extend(other.lit);
        self.white_alone.extend(other.white_alone);
    }

    /// In the shapes the game's picture has, from the back to the front.
    pub fn in_shapes(&self, count: usize) -> Option<Vec<Vec<u8>>> {
        let mut layers = match count {
            0 | 1 => return None,
            2 if !self.lit.is_empty() => vec![(WHITE, &self.white_alone), (LIT, &self.lit)],
            _ => vec![(WHITE, &self.white), (BLACK, &self.black), (LIT, &self.lit)],
        };
        let nothing = Vec::new();
        layers.resize(count, (BLACK, &nothing));
        layers.into_iter().map(|(colour, outlines)| shape(colour, outlines)).collect()
    }
}

/// As large as it goes into the middle of `place`.
fn fitted(from: Bounds, place: Bounds, most_height: f64) -> impl Fn(Point) -> Point {
    let size = ((place[2] - place[0]) / (from[2] - from[0])).min((place[3] - place[1]).min(most_height) / (from[3] - from[1]));
    let middle = |bounds: Bounds, axis: usize| (bounds[axis] + bounds[axis + 2]) / 2.0;
    move |point| [0, 1].map(|axis| middle(place, axis) + (point[axis] - middle(from, axis)) * size)
}

fn button_of_the_mouse(key: Key) -> Option<Part> {
    Some(match key.0 {
        0x01 => Part::LeftButton,
        0x02 => Part::RightButton,
        0x04 => Part::Wheel,
        0x05 => Part::BackButton,
        0x06 => Part::ForwardButton,
        _ => return None,
    })
}

pub fn can_be_drawn(sign: Sign) -> bool {
    !matches!(sign, Sign::Key(key) if button_of_the_mouse(key).is_none() && text_of(key).is_none())
}

/// What stands in one place of a picture.
enum Item {
    Cap(String),
    Mouse(Layers, Bounds),
}

impl Item {
    fn of(sign: Sign) -> Option<Self> {
        let (layers, bounds) = match sign {
            Sign::Key(key) => match button_of_the_mouse(key) {
                Some(part) => mouse_picture::button(part),
                None => return text_of(key).map(Self::Cap),
            },
            Sign::Wheel { is_up } => mouse_picture::wheel(is_up),
            Sign::Mouse(way) => mouse_picture::moved(&[way])?,
        };
        Some(Self::Mouse(layers, bounds))
    }

    /// The letters on a cap; 0 for a mouse.
    fn letters(&self) -> usize {
        if let Self::Cap(text) = self { text.chars().count() } else { 0 }
    }

    fn is_a_mouse(&self) -> bool {
        matches!(self, Self::Mouse(..))
    }

    /// `letters_in` is the place on the cap for them, and how high they may be.
    fn draw(self, place: Bounds, letters_in: (Bounds, f64), letters: &Letters) -> Option<Layers> {
        match self {
            Self::Mouse(layers, from) => Some(layers.moved(fitted(from, place, f64::MAX))),
            Self::Cap(text) => {
                let written = letters.outlines(&text)?;
                let fit = fitted(bounds(&written), letters_in.0, letters_in.1);
                let written: Vec<Outline> = written.iter().map(|outline| outline.moved(&fit)).collect();
                let cap = rounded(place, [0.21 * (place[2] - place[0]).min(place[3] - place[1]); 4]);
                let white_alone = std::iter::once(cap.clone()).chain(written.iter().map(Outline::reversed)).collect();
                Some(Layers { white: vec![cap], black: written, lit: Vec::new(), white_alone })
            }
        }
    }
}

fn alone(item: Item, letters: &Letters) -> Option<Layers> {
    const CAP: Bounds = [50.0, 50.0, 1230.0, 1230.0];
    const LETTERS: Bounds = [250.0, 250.0, 1030.0, 1030.0];
    let place = if let Item::Mouse(_, own) = &item { *own } else { CAP };
    item.draw(place, (LETTERS, 640.0), letters)
}

fn beside_each_other([left, right]: [Item; 2]) -> Vec<(Item, Bounds)> {
    let place = |item: Item, from, to| {
        let [top, bottom] = if item.is_a_mouse() { [140.0, 1140.0] } else { [210.0, 1070.0] };
        (item, [from, top, to, bottom])
    };
    vec![place(left, -110.0, 590.0), place(right, 690.0, 1390.0)]
}

fn above_each_other([upper, lower]: [Item; 2]) -> Vec<(Item, Bounds)> {
    let place = |item: Item, top: f64, bottom: f64| {
        let half = match item.letters() {
            0 => return (item, [260.0, top - 8.0, 1020.0, bottom + 8.0]),
            1 => 320.0,
            2 => 430.0,
            3 => 510.0,
            _ => 590.0,
        };
        (item, [640.0 - half, top, 640.0 + half, bottom])
    };
    vec![place(upper, 20.0, 592.0), place(lower, 688.0, 1260.0)]
}

/// One above the other three, as the arrows of a keyboard.
fn as_the_arrows([up, down, left, right]: [Item; 4]) -> Vec<(Item, Bounds)> {
    const FROM: f64 = -140.0;
    const TO: f64 = 1420.0;
    const BETWEEN: f64 = 64.0;
    let share = |item: &Item| match item.letters() {
        0 => 1.04,
        1 => 1.0,
        2 => 1.16,
        _ => 1.3,
    };
    let row = [left, down, right];
    let one = (TO - FROM - 2.0 * BETWEEN) / row.iter().map(share).sum::<f64>();
    let mut from = FROM;
    let mut placed: Vec<(Item, Bounds)> = row
        .into_iter()
        .map(|item| {
            let to = from + one * share(&item);
            let [top, bottom] = if item.is_a_mouse() { [670.0, 1274.0] } else { [684.0, 1260.0] };
            (item, [std::mem::replace(&mut from, to + BETWEEN), top, to, bottom])
        })
        .collect();
    let middle = (placed[1].1[0] + placed[1].1[2]) / 2.0;
    let (half, [top, bottom]) = match up.letters() {
        0 => (250.0, [10.0, 606.0]),
        1 => (250.0, [20.0, 596.0]),
        2 => (300.0, [20.0, 596.0]),
        _ => (360.0, [20.0, 596.0]),
    };
    placed.push((up, [middle - half, top, middle + half, bottom]));
    placed
}

/// The picture for one key, whatever it does.
pub fn picture_of_a_key(key: Key, letters: &Letters) -> Option<Layers> {
    alone(Item::of(Sign::Key(key))?, letters)
}

/// The picture for these controls together, which are one, two that belong together, or the
/// four ways of a stick or a cross in the order of `Way`. Nothing where one of them has no key.
pub fn picture(controls: &[Control], signs: &Signs, letters: &Letters) -> Option<Layers> {
    let found: Vec<Sign> = controls.iter().map(|control| signs.sign(*control, can_be_drawn)).collect::<Option<_>>()?;
    let ways: Option<Vec<Way>> = found.iter().map(|sign| if let Sign::Mouse(way) = sign { Some(*way) } else { None }).collect();
    if let Some(ways) = ways {
        return mouse_picture::moved(&ways).map(|(layers, _)| layers);
    }
    let items: Vec<Item> = found.into_iter().map(Item::of).collect::<Option<_>>()?;
    let placed = match <[Item; 1]>::try_from(items) {
        Ok([item]) => return alone(item, letters),
        Err(items) => match <[Item; 2]>::try_from(items) {
            Ok(two) if are_up_and_down(controls) => above_each_other(two),
            Ok(two) => beside_each_other(two),
            Err(items) => as_the_arrows(items.try_into().ok()?),
        },
    };
    let mut all = Layers::default();
    for (item, place) in placed {
        let [width, height] = [place[2] - place[0], place[3] - place[1]];
        let (beside, above) = ((width * 0.14).min(height * 0.18), height * 0.16);
        let inner = [place[0] + beside, place[1] + above, place[2] - beside, place[3] - above];
        all.add(item.draw(place, (inner, f64::MAX), letters)?);
    }
    Some(all)
}

fn are_up_and_down(controls: &[Control]) -> bool {
    use crate::input::steering::button::{DOWN, UP};
    matches!(
        controls,
        [Control::Button(UP), Control::Button(DOWN)]
            | [Control::LeftStick(Way::Up), Control::LeftStick(Way::Down)]
            | [Control::RightStick(Way::Up), Control::RightStick(Way::Down)]
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::bindings::Bindings;
    use crate::prompts::look::Look;

    /// Twice the area, larger than 0 for one that runs clockwise on the screen.
    fn area(outline: &Outline) -> f64 {
        let points: Vec<Point> = std::iter::once(outline.start).chain(outline.edges.iter().map(|edge| edge.to())).collect();
        points.windows(2).map(|two| two[0][0] * two[1][1] - two[1][0] * two[0][1]).sum()
    }

    #[test]
    fn every_picture_runs_as_it_must_and_stays_near_its_place() {
        let letters = Letters::read().unwrap();
        for look in Look::ALL {
            let Some(signs) = Signs::of(&Bindings::default(), look) else { continue };
            for (number, controls) in crate::prompts::icons::PICTURED {
                let Some(layers) = picture(controls, &signs, &letters) else { continue };
                let all: Vec<&Outline> = layers.white.iter().chain(&layers.black).chain(&layers.lit).collect();
                let [left, top, right, bottom] = bounds(all.iter().copied());
                assert!(
                    left >= -141.0 && top >= -1.0 && right <= 1421.0 && bottom <= 1281.0,
                    "{number} in {look:?}: {left} {top} {right} {bottom}"
                );
                assert!(layers.white.iter().chain(&layers.lit).all(|outline| area(outline) > 0.0), "{number} in {look:?}");
                assert!((2..5).all(|count| layers.in_shapes(count).is_some_and(|shapes| shapes.len() == count)));
            }
        }
    }

    #[test]
    fn the_seams_of_the_mouse_stay_black() {
        let (layers, _) = mouse_picture::button(Part::Wheel);
        assert_eq!((layers.black.len(), layers.lit.len(), layers.white_alone.len()), (6, 1, 5));
        assert!(area(&layers.black[0]) > 0.0 && layers.black[1..].iter().all(|hole| area(hole) < 0.0));
        let [left, top, right, bottom] = bounds(&layers.black[..1]);
        for part in layers.white_alone.iter().chain(&layers.lit) {
            let inner = bounds([part]);
            assert!(inner[0] > left + 20.0 && inner[1] > top + 20.0 && inner[2] < right - 20.0 && inner[3] < bottom - 20.0);
        }
    }

    #[test]
    fn every_key_that_may_be_named_can_be_written() {
        let letters = Letters::read().unwrap();
        let written: Vec<String> = (0..=255).filter_map(|code| text_of(Key(code))).collect();
        assert!(written.len() > 80);
        let missing: Vec<_> = written.iter().filter(|text| letters.outlines(text).is_none_or(|drawn| drawn.is_empty())).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }
}
