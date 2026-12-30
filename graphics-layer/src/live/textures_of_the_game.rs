//! The one place that answers "which Metal texture of the layer's stands for this object of
//! the game's": asked by the copies between textures and by the present (`Pictures`), and
//! told by whoever of the layer makes textures.
//!
//! An object is the word a texture of the game's keeps for the resource the device made for
//! it: the name the game's copies and its present know a texture by.
//!
//! - **Known**: every texture the game makes that has an object, with its size, from the
//!   game's own making until its giving back (told by the watch of those two functions).
//! - **Said by an owner**: the texture that stands for it, or that the owner has it and why
//!   it cannot be named whole (`stands_for`, `is_refused_by`). One owner for an object; what
//!   is said holds until the game gives the texture back or makes another on the object.
//! - **Asked**: the owner's word where one was said. Where no owner said one the answer is a
//!   refusal by name, counted; nothing is left to anybody.
//!
//! WHAT GOES WHEN: the rows go with the reports of the layer.
use super::answering::LocatedGame;
use crate::pass::bound::ResourceObject;
use crate::pass::copy_host::{NoTextureForACopy, ObjectOfTheDevice};
use crate::platform::present::{Picture, Pictures};
use crate::report::StageReport;
use crate::resources::places::PlacesError;
use crate::resources::resource::{ResourcePlaces, read_resource};
use crate::resources::texture::{TexturePlaces, read_texture};
use graphics_layer_metal::render_pass::TextureHandle;
use std::collections::BTreeMap;
use graphics_layer_metal::fast_hash::{Map as HashMap};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

/// Why no texture is given for an object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoTexture {
    /// No texture the game made has this object now.
    NotATextureOfTheGames,
    /// Its owner has it and cannot name it whole; the owner's reason.
    Refused(&'static str),
    /// No owner said one.
    NobodyHasIt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Said {
    Stands(TextureHandle),
    Refused(&'static str),
}

#[derive(Clone, Copy, Debug)]
struct Known {
    texture: ResourceObject,
    size: [u32; 2],
    said: Option<(&'static str, Said)>,
}

#[derive(Default)]
struct Book {
    by_object: HashMap<usize, Known>,
    object_of: HashMap<usize, usize>,
    counts: BTreeMap<&'static str, u64>,
}

impl Book {
    fn count(&mut self, row: &'static str) {
        *self.counts.entry(row).or_default() += 1;
    }

    fn made(&mut self, texture: ResourceObject, object: usize, size: [u32; 2]) {
        self.given_back(texture);
        if object == 0 {
            return;
        }
        // Another texture of the game's on the same object: the one before is over.
        if let Some(before) = self.by_object.insert(object, Known { texture, size, said: None }) {
            self.object_of.remove(&before.texture.0);
            self.count("AN OBJECT THE GAME MADE A SECOND TEXTURE ON: the one before is forgotten");
        }
        self.object_of.insert(texture.0, object);
    }

    fn given_back(&mut self, texture: ResourceObject) {
        if let Some(object) = self.object_of.remove(&texture.0) {
            self.by_object.remove(&object);
        }
    }

    fn say(&mut self, texture: ResourceObject, owner: &'static str, said: Said) -> bool {
        let known = self.object_of.get(&texture.0).and_then(|object| self.by_object.get_mut(object));
        // Without an object nothing can ask for it.
        let Some(known) = known else {
            return false;
        };
        let two_owners = known.said.is_some_and(|(before, _)| before != owner);
        known.said = Some((owner, said));
        if two_owners {
            self.count("A TEXTURE TWO OWNERS SAID: the later word stands");
        }
        true
    }

    /// The game's texture on `object` and what the owners said of it, in words; counts
    /// nothing.
    fn said_of_the_object(&self, object: usize) -> (Option<ResourceObject>, String) {
        let Some(known) = self.by_object.get(&object) else {
            return (None, "no texture the game made has the resource".to_string());
        };
        let said = match known.said {
            Some((owner, Said::Stands(_))) => format!("{owner} has a texture for the game's texture on the resource"),
            Some((owner, Said::Refused(why))) => format!("{owner} has the game's texture on the resource and names none for it ({why})"),
            None => "no owner said a texture for the game's texture on the resource".to_string(),
        };
        (Some(known.texture), said)
    }

    fn texture_of(&mut self, object: usize) -> Result<Picture, NoTexture> {
        let Some(known) = self.by_object.get(&object).copied() else {
            self.count("REFUSED: no texture the game made has the object");
            return Err(NoTexture::NotATextureOfTheGames);
        };
        match known.said {
            Some((_, Said::Stands(texture))) => {
                self.count("answered: an owner's texture");
                Ok(Picture { texture, size: known.size })
            }
            Some((_, Said::Refused(why))) => {
                self.count(why);
                Err(NoTexture::Refused(why))
            }
            None => {
                self.count("REFUSED: nobody has a texture for the object");
                Err(NoTexture::NobodyHasIt)
            }
        }
    }
}

struct Places {
    textures: TexturePlaces,
    resources: ResourcePlaces,
}

/// The textures of the layer by the objects of the game's.
pub struct TexturesOfTheGame {
    places: OnceLock<Places>,
    book: Mutex<Option<Book>>,
}

/// The one of the running game.
pub static TEXTURES: TexturesOfTheGame = TexturesOfTheGame::new();

impl TexturesOfTheGame {
    const fn new() -> Self {
        Self {
            places: OnceLock::new(),
            book: Mutex::new(None),
        }
    }

    /// One that knows `texture` on `object`, as after the game's making.
    #[cfg(test)]
    pub(super) fn knowing(texture: ResourceObject, object: usize, size: [u32; 2]) -> Self {
        let textures = Self::new();
        textures.with_the_book(|book| book.made(texture, object, size));
        textures
    }

    fn book(&self) -> MutexGuard<'_, Option<Book>> {
        self.book.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn with_the_book<Answer>(&self, then: impl FnOnce(&mut Book) -> Answer) -> Answer {
        then(self.book().get_or_insert_with(Book::default))
    }

    /// From now on the textures the game makes are known here.
    pub fn turn_on(&self, game: &LocatedGame<'_>) -> Result<(), PlacesError> {
        let places = Places {
            textures: TexturePlaces::from_fields(|field| game.field(field))?,
            resources: ResourcePlaces::from_fields(|field| game.field(field))?,
        };
        let _ = self.places.set(places);
        Ok(())
    }

    /// The game has made `texture`.
    ///
    /// # Safety
    /// `texture` must be a live texture of sga the game has just made.
    pub unsafe fn a_texture_was_made(&self, texture: ResourceObject) {
        let Some(places) = self.places.get() else { return };
        // SAFETY: passed on from the caller.
        let (object, facts) = unsafe {
            (
                read_resource(&places.resources, texture).object_of_the_host,
                read_texture(&places.textures, texture),
            )
        };
        self.with_the_book(|book| book.made(texture, object, [facts.width, facts.height]));
    }

    /// The game gives `texture` back: what was said of it is over.
    pub fn a_texture_is_given_back(&self, texture: ResourceObject) {
        if self.places.get().is_some() {
            self.with_the_book(|book| book.given_back(texture));
        }
    }

    /// `owner` has made `stands` for `texture`, whole: every level and layer the game's has.
    /// The owner keeps it alive for every list recorded while this stands. False where the
    /// texture has no object and nothing asks for it.
    pub fn stands_for(&self, texture: ResourceObject, owner: &'static str, stands: TextureHandle) -> bool {
        self.with_the_book(|book| book.say(texture, owner, Said::Stands(stands)))
    }

    /// `owner` has `texture` and cannot name it whole to a list; `why` is the row it is
    /// counted in when asked for.
    pub fn is_refused_by(&self, texture: ResourceObject, owner: &'static str, why: &'static str) -> bool {
        self.with_the_book(|book| book.say(texture, owner, Said::Refused(why)))
    }

    /// The texture of the layer's for the object `object` of the game's, with the size of the
    /// game's texture.
    pub fn texture_of(&self, object: usize) -> Result<Picture, NoTexture> {
        self.with_the_book(|book| book.texture_of(object))
    }

    /// The game's texture on the object `object`, if one is known, and what the owners said
    /// of it, in words. For the frame book's rows of marked views; counts nothing.
    pub fn said_of_the_object(&self, object: usize) -> (Option<ResourceObject>, String) {
        self.with_the_book(|book| book.said_of_the_object(object))
    }

    /// The texture of the layer's for the texture `texture` of the game's; nothing where the
    /// game's texture has no object or nobody has a texture for it (counted as `texture_of`).
    pub fn texture_of_the_games(&self, texture: ResourceObject) -> Option<TextureHandle> {
        self.with_the_book(|book| {
            let object = book.object_of.get(&texture.0).copied().ok_or(NoTexture::NotATextureOfTheGames)?;
            book.texture_of(object)
        })
        .ok()
        .map(|picture| picture.texture)
    }

    pub fn report(&self) -> Option<StageReport> {
        let book = self.book();
        let book = book.as_ref()?;
        let mut counts: Vec<(&'static str, u64)> = book.counts.iter().map(|(name, count)| (*name, *count)).collect();
        counts.push(("textures of the game's with an object, now", book.by_object.len() as u64));
        let said = book.by_object.values().filter(|known| known.said.is_some()).count();
        counts.push(("of them said by an owner", said as u64));
        Some(StageReport {
            name: "textures_of_the_game".to_string(),
            counts,
            first_difference: None,
        })
    }
}

/// The present names the resource the device made for a texture: the object.
impl Pictures for TexturesOfTheGame {
    fn picture_of(&self, resource: ResourceObject) -> Option<Picture> {
        self.texture_of(resource.0).ok()
    }
}

/// For a copy between textures: the texture alone. Every refusal is counted here by name.
pub fn texture_for_a_copy(object: ObjectOfTheDevice) -> Result<TextureHandle, NoTextureForACopy> {
    use super::streamed_textures_of_the_layer::{NOT_BROUGHT_YET, wait_until_it_stands};
    // A texture with bytes of the game's memory stands once its levels are brought, by
    // another thread: a copy that names it before waits for that here, in the game's call.
    let not_brought_yet = TEXTURES.with_the_book(|book| match book.by_object.get(&object.0) {
        Some(known) if matches!(known.said, Some((_, Said::Refused(why))) if why == NOT_BROUGHT_YET) => Some(known.texture),
        _ => None,
    });
    if let Some(texture) = not_brought_yet {
        wait_until_it_stands(texture);
    }
    if let Some(texture) = TEXTURES.with_the_book(|book| book.by_object.get(&object.0).map(|known| known.texture)) {
        super::written_depth_planes::others_may_write(texture);
    }
    TEXTURES
        .texture_of(object.0)
        .map(|picture| picture.texture)
        .map_err(|_| NoTextureForACopy)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXTURE: ResourceObject = ResourceObject(0x1000);
    const OBJECT: usize = 0x77;
    const SIZE: [u32; 2] = [640, 360];

    #[test]
    fn what_is_said_of_an_object_names_the_owner_and_its_word_or_that_there_is_none() {
        let mut book = made();
        assert_eq!(
            book.said_of_the_object(OBJECT),
            (
                Some(TEXTURE),
                "no owner said a texture for the game's texture on the resource".to_string()
            )
        );
        book.say(TEXTURE, "an owner", Said::Refused("not brought yet"));
        assert_eq!(
            book.said_of_the_object(OBJECT).1,
            "an owner has the game's texture on the resource and names none for it (not brought yet)"
        );
        book.say(TEXTURE, "an owner", Said::Stands(TextureHandle(4)));
        assert_eq!(
            book.said_of_the_object(OBJECT).1,
            "an owner has a texture for the game's texture on the resource"
        );
        assert_eq!(
            book.said_of_the_object(0x78),
            (None, "no texture the game made has the resource".to_string())
        );
        assert!(book.counts.is_empty(), "asking in words counts nothing");
    }

    fn made() -> Book {
        let mut book = Book::default();
        book.made(TEXTURE, OBJECT, SIZE);
        book
    }

    #[test]
    fn an_owners_word_is_the_answer() {
        let mut book = made();
        assert!(book.say(TEXTURE, "an owner", Said::Stands(TextureHandle(5))));
        let asked = book.texture_of(OBJECT);
        assert_eq!(
            asked,
            Ok(Picture {
                texture: TextureHandle(5),
                size: SIZE
            })
        );
        assert!(book.say(TEXTURE, "an owner", Said::Refused("REFUSED: not whole")));
        let asked = book.texture_of(OBJECT);
        assert_eq!(asked, Err(NoTexture::Refused("REFUSED: not whole")));
        assert_eq!(book.counts["REFUSED: not whole"], 1);
    }

    /// The four an upscale names: colour, depth, motion and output. A depth texture is said
    /// as standing like the others, so none of the four is missing.
    #[test]
    fn an_upscale_finds_its_four_textures_the_depth_among_them() {
        let mut book = Book::default();
        let four = [0x10usize, 0x20, 0x30, 0x40];
        for object in four {
            let texture = ResourceObject(object << 8);
            book.made(texture, object, SIZE);
            assert!(book.say(
                texture,
                "the textures the GPU writes",
                Said::Stands(TextureHandle(object as u64 + 1))
            ));
        }
        let found = four.map(|object| book.texture_of(object).map(|picture| picture.texture));
        assert_eq!(found, four.map(|object| Ok(TextureHandle(object as u64 + 1))));
    }

    #[test]
    fn with_no_owners_word_nobody_is_a_refusal() {
        let mut book = made();
        assert_eq!(book.texture_of(OBJECT), Err(NoTexture::NobodyHasIt));
        assert_eq!(book.texture_of(0x78), Err(NoTexture::NotATextureOfTheGames));
    }

    #[test]
    fn what_was_said_ends_with_the_games_texture_and_with_another_made_on_the_object() {
        let mut book = made();
        book.say(TEXTURE, "an owner", Said::Stands(TextureHandle(5)));
        book.given_back(TEXTURE);
        assert_eq!(book.texture_of(OBJECT), Err(NoTexture::NotATextureOfTheGames));
        assert!(
            !book.say(TEXTURE, "an owner", Said::Stands(TextureHandle(5))),
            "it has no object now"
        );
        book.made(TEXTURE, OBJECT, SIZE);
        book.say(TEXTURE, "an owner", Said::Stands(TextureHandle(5)));
        book.made(ResourceObject(0x2000), OBJECT, SIZE);
        assert_eq!(book.texture_of(OBJECT), Err(NoTexture::NobodyHasIt));
        assert!(!book.say(TEXTURE, "an owner", Said::Stands(TextureHandle(5))));
    }

    #[test]
    fn a_texture_without_an_object_is_not_known() {
        let mut book = Book::default();
        book.made(TEXTURE, 0, SIZE);
        assert!(!book.say(TEXTURE, "an owner", Said::Stands(TextureHandle(5))));
        assert!(book.by_object.is_empty());
    }
}
