//! A movie of the game's menus (Scaleform's `GFX` around the tags of the public SWF format):
//! what its pictures are made of, and a copy of it with more pictures and classes.
use super::script;
use std::collections::HashMap;

mod kind {
    pub const END: u16 = 0;
    pub const SHOW_FRAME: u16 = 1;
    pub const PLACE: u16 = 4;
    pub const REMOVE: u16 = 5;
    pub const BUTTON: u16 = 7;
    pub const PLACE_2: u16 = 26;
    pub const REMOVE_2: u16 = 28;
    pub const SHAPE_3: u16 = 32;
    pub const BUTTON_2: u16 = 34;
    pub const SPRITE: u16 = 39;
    pub const EXPORTS: u16 = 56;
    pub const IMPORTS: u16 = 57;
    pub const PLACE_3: u16 = 70;
    pub const IMPORTS_2: u16 = 71;
    pub const CLASSES: u16 = 76;
    pub const SCRIPT: u16 = 82;
    /// Those that begin with the number of the character they define.
    pub const DEFINE: [u16; 25] = [2, 6, 7, 10, 11, 14, 20, 21, 22, 32, 33, 34, 35, 36, 37, 39, 46, 48, 60, 75, 83, 84, 87, 90, 91];
}

/// The length in a tag's head that says the length follows.
const IS_LONG: u16 = 0x3f;
const HEADER_BYTE_COUNT: usize = 8;

#[derive(Clone, Copy)]
struct Tag<'a> {
    kind: u16,
    body: &'a [u8],
    /// With its head.
    whole: &'a [u8],
}

fn number(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(*bytes.get(at..)?.first_chunk()?))
}

fn long_number(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*bytes.get(at..)?.first_chunk()?))
}

/// Up to the one that ends them, which must be there.
fn tags(mut bytes: &[u8]) -> Option<Vec<Tag<'_>>> {
    let mut found = Vec::new();
    loop {
        let head = number(bytes, 0)?;
        let (begins, byte_count) = match head & IS_LONG {
            IS_LONG => (6, long_number(bytes, 2)? as usize),
            short => (2, short.into()),
        };
        let (whole, rest) = bytes.split_at_checked(begins + byte_count)?;
        found.push(Tag { kind: head >> 6, body: &whole[begins..], whole });
        if head >> 6 == kind::END {
            return Some(found);
        }
        bytes = rest;
    }
}

fn tag(kind: u16, body: &[u8]) -> Vec<u8> {
    let mut tag = match u16::try_from(body.len()) {
        Ok(short) if short < IS_LONG => (kind << 6 | short).to_le_bytes().to_vec(),
        _ => [&(kind << 6 | IS_LONG).to_le_bytes()[..], &(body.len() as u32).to_le_bytes()].concat(),
    };
    tag.extend(body);
    tag
}

/// What a tag of a timeline does.
enum Step {
    /// A character is placed. Its number stands `at` this byte of the tag.
    Places {
        depth: u16,
        character: u16,
        at: usize,
        is_plain: bool,
    },
    /// Something placed is changed or taken away.
    Changes,
    /// Nobody here can read it.
    Unknown,
    NextFrame,
    Other,
}

fn step(tag: Tag) -> Option<Step> {
    const MOVES: u8 = 1;
    const NAMES_A_CHARACTER: u8 = 2;
    const IS_A_MASK: u8 = 0x40;
    Some(match tag.kind {
        kind::SHOW_FRAME => Step::NextFrame,
        kind::PLACE => Step::Places { depth: number(tag.body, 2)?, character: number(tag.body, 0)?, at: 0, is_plain: true },
        kind::PLACE_2 => match tag.body.first()? {
            how if how & NAMES_A_CHARACTER != 0 => {
                let is_plain = how & (MOVES | IS_A_MASK) == 0;
                Step::Places { depth: number(tag.body, 1)?, character: number(tag.body, 3)?, at: 3, is_plain }
            }
            _ => Step::Changes,
        },
        kind::REMOVE | kind::REMOVE_2 => Step::Changes,
        kind::PLACE_3 => Step::Unknown,
        _ => Step::Other,
    })
}

/// A count, then for each character its number and a name that ends in 0.
fn names(table: &[u8]) -> Option<Vec<(u16, &[u8])>> {
    let mut rest = table.get(2..)?;
    let mut name = || {
        let character = number(rest, 0)?;
        let end = 2 + rest[2..].iter().position(|byte| *byte == 0)?;
        let name = &rest[2..end];
        rest = &rest[end + 1..];
        Some((character, name))
    };
    (0..number(table, 0)?).map(|_| name()).collect()
}

/// One frame with nothing in it.
fn empty_sprite(number: &[u8]) -> Vec<u8> {
    [number, &1_u16.to_le_bytes(), &tag(kind::SHOW_FRAME, &[]), &tag(kind::END, &[])].concat()
}

/// A sprite of the movie once more, under a class of its own.
pub struct Copy {
    pub sprite: u16,
    pub class: Vec<u8>,
    /// What its shapes show, by their numbers in the movie; those not here stay.
    pub shapes: HashMap<u16, Vec<u8>>,
}

pub struct Movie<'a> {
    header: &'a [u8],
    tags: Vec<Tag<'a>>,
}

/// Whether a movie of this length that is not packed begins so.
fn begins_a_movie(header: &[u8; HEADER_BYTE_COUNT], byte_count: usize) -> bool {
    header.starts_with(b"GFX") && long_number(header, 4) == u32::try_from(byte_count).ok()
}

impl<'a> Movie<'a> {
    pub fn read(bytes: &'a [u8]) -> Option<Self> {
        if !begins_a_movie(bytes.first_chunk()?, bytes.len()) {
            return None;
        }
        // The size of the picture in four numbers of so many bits, the frames in a second and
        // their count.
        let bits = usize::from(bytes.get(HEADER_BYTE_COUNT)? >> 3);
        let (header, rest) = bytes.split_at_checked(HEADER_BYTE_COUNT + (5 + 4 * bits).div_ceil(8) + 4)?;
        Some(Self { header, tags: tags(rest)? })
    }

    fn of_kind(&self, kind: u16) -> impl Iterator<Item = &'a [u8]> {
        self.tags.iter().filter(move |tag| tag.kind == kind).map(|tag| tag.body)
    }

    /// The only one of its kind with this number.
    fn defined(&self, kind: u16, character: u16) -> Option<&'a [u8]> {
        let mut found = self.of_kind(kind).filter(|body| number(body, 0) == Some(character));
        found.next().filter(|_| found.next().is_none())
    }

    /// The classes of the characters.
    pub fn classes(&self) -> Option<Vec<(u16, &'a [u8])>> {
        Some(self.of_kind(kind::CLASSES).map(names).collect::<Option<Vec<_>>>()?.concat())
    }

    /// How often each character is placed anywhere. Nothing where something cannot be read.
    pub fn uses(&self) -> Option<HashMap<u16, u32>> {
        if self.tags.iter().any(|tag| [kind::BUTTON, kind::BUTTON_2].contains(&tag.kind)) {
            return None;
        }
        let in_sprites = self.of_kind(kind::SPRITE).map(|body| tags(body.get(4..)?)).collect::<Option<Vec<_>>>()?;
        let mut uses = HashMap::new();
        for tag in in_sprites.into_iter().flatten().chain(self.tags.iter().copied()) {
            match step(tag)? {
                Step::Places { character, .. } => *uses.entry(character).or_insert(0) += 1,
                Step::Unknown => return None,
                Step::Changes | Step::NextFrame | Step::Other => {}
            }
        }
        Some(uses)
    }

    /// The shapes of a sprite from the back to the front, if it is one picture that never
    /// changes and each shape is defined once.
    pub fn still_shapes(&self, sprite: u16) -> Option<Vec<u16>> {
        let mut placed = Vec::new();
        let mut is_first_frame = true;
        for tag in tags(self.defined(kind::SPRITE, sprite)?.get(4..)?)? {
            match step(tag)? {
                Step::Places { depth, character, is_plain: true, .. } if is_first_frame => placed.push((depth, character)),
                Step::Places { .. } | Step::Changes | Step::Unknown => return None,
                Step::NextFrame => is_first_frame = false,
                Step::Other => {}
            }
        }
        placed.sort_unstable();
        let is_plain = placed.windows(2).all(|two| two[0].0 != two[1].0)
            && placed.iter().all(|(_, shape)| self.defined(kind::SHAPE_3, *shape).is_some());
        is_plain.then(|| placed.into_iter().map(|(_, shape)| shape).collect())
    }

    fn highest_character(&self) -> Option<u16> {
        let defined = self.tags.iter().filter(|tag| kind::DEFINE.contains(&tag.kind)).filter_map(|tag| number(tag.body, 0));
        let mut named = Vec::new();
        for tag in &self.tags {
            // Imports begin with where from, the second kind has two bytes more.
            let behind_address = || Some(tag.body.iter().position(|byte| *byte == 0)? + 1);
            let table = match tag.kind {
                kind::CLASSES | kind::EXPORTS => tag.body,
                kind::IMPORTS => tag.body.get(behind_address()?..)?,
                kind::IMPORTS_2 => tag.body.get(behind_address()? + 2..)?,
                _ => continue,
            };
            named.extend(names(table)?.into_iter().map(|(character, _)| character));
        }
        defined.chain(named).max()
    }

    /// The movie with the copies and the classes of `script` before its first frame is shown.
    /// `replaced` are sprites whose classes `script` defines anew, and which now show what the
    /// new class puts into them, so their own pictures go. The old classes get another name,
    /// and the movie's names for its characters come after the new ones.
    pub fn with(&self, copies: &[Copy], script: &[u8], replaced: &[(u16, &[u8])]) -> Option<Vec<u8>> {
        let is_replaced = |body: &[u8]| replaced.iter().any(|(sprite, _)| number(body, 0) == Some(*sprite));
        let classes: Vec<&[u8]> = replaced.iter().map(|(_, class)| *class).collect();
        let mut last = self.highest_character()?;
        let mut new_number = || {
            last = last.checked_add(1)?;
            Some(last)
        };
        let mut added = Vec::new();
        let mut table = u16::try_from(copies.len()).ok()?.to_le_bytes().to_vec();
        for copy in copies {
            let body = self.defined(kind::SPRITE, copy.sprite)?;
            let mut timeline = Vec::new();
            for tag in tags(body.get(4..)?)? {
                let Step::Places { character, at, .. } = step(tag)? else {
                    timeline.extend(tag.whole);
                    continue;
                };
                let shape = new_number()?;
                let shown = match copy.shapes.get(&character) {
                    Some(drawn) => drawn,
                    None => self.defined(kind::SHAPE_3, character)?.get(2..)?,
                };
                added.extend(self::tag(kind::SHAPE_3, &[&shape.to_le_bytes(), shown].concat()));
                let mut placed = tag.body.to_vec();
                placed.get_mut(at..at + 2)?.copy_from_slice(&shape.to_le_bytes());
                timeline.extend(self::tag(tag.kind, &placed));
            }
            let sprite = new_number()?;
            added.extend(tag(kind::SPRITE, &[&sprite.to_le_bytes(), &body[2..4], &timeline].concat()));
            table.extend(sprite.to_le_bytes());
            table.extend(&copy.class);
            table.push(0);
        }
        added.extend(tag(kind::EXPORTS, &table));
        added.extend(tag(kind::SCRIPT, script));
        added.extend(tag(kind::CLASSES, &table));

        // A movie of one frame may not say that it is shown.
        let end_of_frame = self.tags.iter().position(|tag| tag.kind == kind::SHOW_FRAME).unwrap_or(self.tags.len() - 1);
        let mut out = self.header.to_vec();
        let mut names_of_its_own = Vec::new();
        for (index, tag) in self.tags.iter().enumerate() {
            if index == end_of_frame {
                out.append(&mut added);
                out.append(&mut names_of_its_own);
            }
            match tag.kind {
                kind::EXPORTS | kind::CLASSES if index < end_of_frame => names_of_its_own.extend(tag.whole),
                kind::SCRIPT => out.extend(self::tag(kind::SCRIPT, &script::with_other_names(tag.body, &classes)?)),
                kind::SPRITE if is_replaced(tag.body) => out.extend(self::tag(kind::SPRITE, &empty_sprite(&tag.body[..2]))),
                _ => out.extend(tag.whole),
            }
        }
        let byte_count = u32::try_from(out.len()).ok()?;
        out[4..HEADER_BYTE_COUNT].copy_from_slice(&byte_count.to_le_bytes());
        Some(out)
    }
}

/// Movies made by hand, for the tests.
#[cfg(test)]
pub mod by_hand {
    use super::*;

    /// Each sprite with its shapes and its class; a shape shows its own number.
    pub fn movie(sprites: &[(u16, Vec<u16>, String)]) -> Vec<u8> {
        let mut bytes = b"GFX\x0b\0\0\0\0\0\0\x1e\x01\0".to_vec();
        let mut table = (sprites.len() as u16).to_le_bytes().to_vec();
        for (sprite, shapes, class) in sprites {
            let mut body = [sprite.to_le_bytes(), [1, 0]].concat();
            for (depth, shape) in (1_u16..).zip(shapes) {
                bytes.extend(tag(kind::SHAPE_3, &[shape.to_le_bytes(), shape.to_be_bytes()].concat()));
                body.extend(tag(kind::PLACE_2, &[&[0b110][..], &depth.to_le_bytes(), &shape.to_le_bytes()].concat()));
            }
            body.extend([tag(kind::SHOW_FRAME, &[]), tag(kind::END, &[])].concat());
            bytes.extend(tag(kind::SPRITE, &body));
            table.extend(sprite.to_le_bytes());
            table.extend(class.bytes().chain([0]));
        }
        bytes.extend([tag(kind::CLASSES, &table), tag(kind::SHOW_FRAME, &[]), tag(kind::END, &[])].concat());
        let byte_count = bytes.len() as u32;
        bytes[4..8].copy_from_slice(&byte_count.to_le_bytes());
        bytes
    }

    /// The bodies of the shapes a class shows.
    pub fn shown(movie: &Movie, class: &[u8]) -> Vec<Vec<u8>> {
        let sprite = movie.classes().unwrap().iter().find(|(_, name)| *name == class).unwrap().0;
        let shapes = movie.still_shapes(sprite).unwrap();
        shapes.iter().map(|shape| movie.defined(kind::SHAPE_3, *shape).unwrap()[2..].to_vec()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_stands_beside_the_movies_own() {
        let bytes = by_hand::movie(&[(9, vec![3, 2], "a.B".into())]);
        let movie = Movie::read(&bytes).unwrap();
        assert_eq!(movie.still_shapes(9), Some(vec![3, 2]));
        assert_eq!(movie.uses().unwrap()[&3], 1);
        let copy = Copy { sprite: 9, class: b"a.C".to_vec(), shapes: HashMap::from([(2, vec![7; 80])]) };
        let made = movie.with(&[copy], b"script", &[]).unwrap();
        let made = Movie::read(&made).unwrap();
        assert_eq!(made.classes().unwrap(), [(12, &b"a.C"[..]), (9, b"a.B")]);
        assert_eq!(by_hand::shown(&made, b"a.B"), [[0, 3], [0, 2]]);
        assert_eq!(by_hand::shown(&made, b"a.C"), [vec![0, 3], vec![7; 80]]);
        let made = movie.with(&[], b"script", &[(9, b"a.B")]).unwrap();
        assert!(by_hand::shown(&Movie::read(&made).unwrap(), b"a.B").is_empty(), "its new class fills it");
    }

    #[test]
    fn what_is_cut_short_is_no_movie() {
        let mut bytes = by_hand::movie(&[(9, vec![3], "a.B".into())]);
        assert!(Movie::read(&bytes[..bytes.len() - 1]).is_none(), "its length is not the one it names");
        bytes.truncate(bytes.len() - 2);
        let byte_count = bytes.len() as u32;
        bytes[4..8].copy_from_slice(&byte_count.to_le_bytes());
        assert!(Movie::read(&bytes).is_none(), "nothing ends its tags");
    }
}
