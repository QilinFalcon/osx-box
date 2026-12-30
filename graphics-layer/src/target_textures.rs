//! The book of the textures the GPU writes: which Metal texture stands for a texture of the
//! game's, the views made of it, and when each goes. The book holds what its maker made
//! (`TargetTextureMaker`) and is the only one to let it go.
//!
//! - **One texture for one texture of the game's**, from the game's making to its giving
//!   back. A new texture holds nothing defined, as the game's rule has it for a texture it
//!   has just made; nothing is cleared here.
//! - **A view** is some levels and slices of the texture in a format: made when first asked
//!   for and kept with its texture, so a pass or a program that names the same view again
//!   gets the same one. How many a texture can have is bounded by what it has (its levels and
//!   slices) and by the formats the layer names.
//! - **Seen in another format** only where both formats are colours with a texel of the same
//!   size. NOT PROVED beyond the pair a GPU case tries (a format and its sRGB form): Metal's
//!   header asks for "compatible" formats and gives no table, so the device may still refuse,
//!   which is counted. A depth texture is seen in its own format alone.
//! - **Going.** A texture the game gives back is taken out at a moment of the recording
//!   (`ListsOfTheGame::moment`). A list recorded by then may still name it, and reads the
//!   heap of views only when it runs: so once every such list has run the texture is the
//!   caller's to hide from programs (`due_to_be_hidden`, `is_hidden`), and it is let go, its
//!   views first, once every list recorded up to the hiding has run (`let_go_what_has_run`).
use crate::memory::waiting::Waiting;
use crate::pass::bound::ResourceObject;
use crate::submission::lists_of_the_game::Moment;
use graphics_layer_metal::library_memory::MadeTexture;
use graphics_layer_metal::library_target_textures::{NoTargetTexture, NoViewOfATargetTexture, TargetTextureMaker, ViewOfATargetTexture};
use graphics_layer_metal::pixel_format::TargetPixelFormat;
use graphics_layer_metal::render_pass::TextureHandle;
use graphics_layer_metal::target_texture::TargetTextureDescription;
use graphics_layer_metal::texture_view::ViewTextureType;
use std::collections::BTreeMap;
use graphics_layer_metal::fast_hash::{Map as HashMap};

/// Why there is no view of a texture of the game's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NoView {
    /// The book holds no texture for the game's.
    NoTextureOfTheLayers,
    ADepthTextureInAnotherFormat,
    AFormatOfAnotherTexelSize,
    NotMade(NoViewOfATargetTexture),
}

impl NoView {
    pub const fn in_words(self) -> &'static str {
        use NoViewOfATargetTexture as Maker;
        match self {
            Self::NoTextureOfTheLayers => "no view: the layer made no texture for the game's",
            Self::ADepthTextureInAnotherFormat => "no view: a depth texture asked for in another format",
            Self::AFormatOfAnotherTexelSize => "no view: a format whose texel has another size than the texture's",
            Self::NotMade(Maker::OutsideItsTexture) => "no view: levels or slices the texture does not have",
            Self::NotMade(Maker::OfATypeNotMade) => "no view: of a type the library does not make",
            Self::NotMade(Maker::OfATextureSeenInItsFormatOnly) => "no view: the texture was not made to be seen in another format",
            Self::NotMade(Maker::RefusedByTheDevice) => "no view: refused by the device",
            Self::NotMade(Maker::NotAnswered) => "no view: the library did not answer",
        }
    }
}

/// Why a pass gets no texture for a target of the game's.
/// What a pass attaches for a target: the layer's texture for the game's as the target's view
/// sees it, and the pixel format it has there, which the pipeline of every draw of the pass
/// is made for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttachedTexture {
    pub handle: TextureHandle,
    pub pixel_format: TargetPixelFormat,
}

/// What a list finds behind a handle of the book's: the texture, or a view of one from the
/// view's first level on, in the view's format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeenByAHandle {
    pub pixel_format: TargetPixelFormat,
    pub texture_type: ViewTextureType,
    /// Of the first level the handle shows.
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub sample_count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NoTextureOfATarget {
    /// The view names a format the layer has no pixel format for; by sga's number.
    FormatOfTheView(u8),
    NoView(NoView),
}

/// Whether a texture made in `of_the_texture` may be asked for in `of_the_view`.
pub fn may_be_seen_in(of_the_texture: TargetPixelFormat, of_the_view: TargetPixelFormat) -> Result<(), NoView> {
    use TargetPixelFormat::{Colour, Depth, StencilInTheSecondComponent};
    match (of_the_texture, of_the_view) {
        _ if of_the_texture == of_the_view => Ok(()),
        (Colour(texture), Colour(view)) if texture.byte_count_of_a_texel() == view.byte_count_of_a_texel() => Ok(()),
        (Colour(_), Colour(_)) => Err(NoView::AFormatOfAnotherTexelSize),
        // The stencil plane is seen of the depth texture that has it.
        (Depth(texture), StencilInTheSecondComponent(view)) if texture == view && texture.has_a_stencil_plane() => Ok(()),
        (Depth(_) | StencilInTheSecondComponent(_), _) | (_, Depth(_) | StencilInTheSecondComponent(_)) => {
            Err(NoView::ADepthTextureInAnotherFormat)
        }
    }
}

/// All of a texture as it was made, as a view names it.
fn all_of(description: &TargetTextureDescription) -> ViewOfATargetTexture {
    ViewOfATargetTexture {
        pixel_format: description.pixel_format,
        texture_type: description.texture_type,
        first_level: 0,
        level_count: description.mip_count,
        first_slice: 0,
        slice_count: description.layer_count,
    }
}

/// A texture of the layer's with its views.
#[derive(Debug)]
struct Made {
    texture: MadeTexture,
    description: TargetTextureDescription,
    views: Vec<(ViewOfATargetTexture, MadeTexture)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub made: u64,
    pub not_made: BTreeMap<NoTargetTexture, u64>,
    /// The game made a texture where one it never gave back stood: the one before went.
    pub made_again_without_a_giving_back: u64,
    pub given_back: u64,
    pub let_go: u64,
    pub views_made: u64,
    pub no_view: BTreeMap<NoView, u64>,
    pub standing: u64,
    pub waiting_to_go: u64,
    pub views_standing: u64,
    /// Of the texels of the standing textures; what the device takes is at least this.
    pub bytes_standing: u64,
    pub most_bytes_standing: u64,
}

/// The textures that are to be hidden from programs at one moment.
#[derive(Debug)]
pub struct Due(Vec<Made>);

impl Due {
    pub fn is_nothing(&self) -> bool {
        self.0.is_empty()
    }

    /// The textures themselves; their views go with them.
    pub fn textures(&self) -> impl Iterator<Item = TextureHandle> {
        self.0.iter().map(|made| made.texture.texture)
    }
}

pub struct TargetTextures<M: TargetTextureMaker> {
    maker: M,
    /// By the game's texture.
    made: HashMap<usize, Made>,
    /// Taken out, and still shown to programs.
    going: Waiting<Made>,
    /// Hidden from programs, and not yet let go.
    hidden: Waiting<Made>,
    counts: Counts,
}

impl<M: TargetTextureMaker> TargetTextures<M> {
    pub fn new(maker: M) -> Self {
        Self {
            maker,
            made: HashMap::default(),
            going: Waiting::default(),
            hidden: Waiting::default(),
            counts: Counts::default(),
        }
    }

    pub fn counts(&self) -> Counts {
        Counts {
            standing: self.made.len() as u64,
            waiting_to_go: (self.going.count() + self.hidden.count()) as u64,
            views_standing: self.made.values().map(|made| made.views.len() as u64).sum(),
            ..self.counts.clone()
        }
    }

    /// The game has made `texture`, which is to be `description`; `at` is now.
    pub fn a_texture_is_made(
        &mut self,
        texture: ResourceObject,
        description: &TargetTextureDescription,
        at: Moment,
    ) -> Result<MadeTexture, NoTargetTexture> {
        if self.take_out(texture, at) {
            self.counts.made_again_without_a_giving_back += 1;
        }
        let made = self.maker.texture(description).inspect_err(|why| {
            *self.counts.not_made.entry(*why).or_default() += 1;
        })?;
        self.counts.made += 1;
        self.counts.bytes_standing += description.byte_count_of_the_texels();
        self.counts.most_bytes_standing = self.counts.most_bytes_standing.max(self.counts.bytes_standing);
        let made = Made {
            texture: made,
            description: *description,
            views: Vec::new(),
        };
        Ok(self.made.entry(texture.0).insert_entry(made).get().texture)
    }

    /// The texture of the layer's for `texture`, and what it was made as.
    /// The description of the texture `handle` is, or is a view of; nothing where the book
    /// does not hold it any more. For whoever describes work that names the handle.
    pub fn described_by_its_handle(&self, handle: TextureHandle) -> Option<&TargetTextureDescription> {
        let is_it = |made: &&Made| made.texture.texture == handle || made.views.iter().any(|(_, view)| view.texture == handle);
        self.made.values().find(is_it).map(|made| &made.description)
    }

    /// What `handle` shows; nothing where the book does not hold it any more. For whoever
    /// copies out of a texture a list names.
    pub fn seen_by_its_handle(&self, handle: TextureHandle) -> Option<SeenByAHandle> {
        self.made.values().find_map(|made| {
            let of = &made.description;
            let from_level = |pixel_format, texture_type, level: u32| SeenByAHandle {
                pixel_format,
                texture_type,
                width: (of.width >> level).max(1),
                height: (of.height >> level).max(1),
                depth: (of.depth >> level).max(1),
                sample_count: of.sample_count,
            };
            if made.texture.texture == handle {
                return Some(from_level(of.pixel_format, of.texture_type, 0));
            }
            let (view, _) = made.views.iter().find(|(_, view)| view.texture == handle)?;
            Some(from_level(view.pixel_format, view.texture_type, view.first_level))
        })
    }

    pub fn texture_of(&self, texture: ResourceObject) -> Option<(MadeTexture, &TargetTextureDescription)> {
        self.made.get(&texture.0).map(|made| (made.texture, &made.description))
    }

    /// All of the texture for `texture` as a texture in `pixel_format`: the texture itself
    /// where that is its own format, else the view of every level and slice in it.
    pub fn whole_in(&mut self, texture: ResourceObject, pixel_format: TargetPixelFormat) -> Result<TextureHandle, NoView> {
        let Some((_, description)) = self.texture_of(texture) else {
            return Err(self.no_view(NoView::NoTextureOfTheLayers));
        };
        let all_of_it = ViewOfATargetTexture {
            pixel_format,
            ..all_of(description)
        };
        self.view_or_the_texture(texture, all_of_it).map(|shown| shown.texture)
    }

    /// What shows `view` of the texture for `texture`: the texture itself where the view is
    /// all of it as it was made, else the view.
    pub fn view_or_the_texture(&mut self, texture: ResourceObject, view: ViewOfATargetTexture) -> Result<MadeTexture, NoView> {
        match self.texture_of(texture) {
            Some((made, description)) if all_of(description) == view => Ok(made),
            _ => self.view(texture, view),
        }
    }

    /// The view `view` of the texture for `texture`: the one made before where it was asked
    /// for before.
    pub fn view(&mut self, texture: ResourceObject, view: ViewOfATargetTexture) -> Result<MadeTexture, NoView> {
        let Some(made) = self.made.get_mut(&texture.0) else {
            return Err(self.no_view(NoView::NoTextureOfTheLayers));
        };
        if let Some((_, before)) = made.views.iter().find(|(of, _)| *of == view) {
            return Ok(*before);
        }
        let seen = may_be_seen_in(made.description.pixel_format, view.pixel_format);
        // SAFETY: the texture is the maker's, held by the book and not let go.
        let new = seen.and_then(|()| unsafe { self.maker.view(made.texture.texture, &view) }.map_err(NoView::NotMade));
        match new {
            Ok(new) => {
                made.views.push((view, new));
                self.counts.views_made += 1;
                Ok(new)
            }
            Err(why) => Err(self.no_view(why)),
        }
    }

    fn no_view(&mut self, why: NoView) -> NoView {
        *self.counts.no_view.entry(why).or_default() += 1;
        why
    }

    /// The game gives `texture` back; `at` is now. False where the book holds none for it.
    pub fn a_texture_is_given_back(&mut self, texture: ResourceObject, at: Moment) -> bool {
        let held = self.take_out(texture, at);
        self.counts.given_back += u64::from(held);
        held
    }

    fn take_out(&mut self, texture: ResourceObject, at: Moment) -> bool {
        let Some(made) = self.made.remove(&texture.0) else {
            return false;
        };
        self.counts.bytes_standing -= made.description.byte_count_of_the_texels();
        self.going.wait(at, made);
        true
    }

    /// Every list recorded up to `run` has run: what was taken out by then is the caller's to
    /// hide from programs and then to say `is_hidden` of.
    pub fn due_to_be_hidden(&mut self, run: Moment) -> Due {
        Due(self.going.free(run).collect())
    }

    /// No program finds `due` any more, and `at` is a moment after that.
    pub fn is_hidden(&mut self, due: Due, at: Moment) {
        for made in due.0 {
            self.hidden.wait(at, made);
        }
    }

    /// Every list recorded up to `run` has run: what was hidden by then goes, the views of a
    /// texture before it.
    pub fn let_go_what_has_run(&mut self, run: Moment) {
        for made in self.hidden.free(run) {
            // SAFETY: made by this maker and held by the book alone; taken out at a moment
            // whose lists have run, no later list was given them, and hidden from programs
            // at a moment whose lists have run too.
            unsafe {
                for (_, view) in &made.views {
                    self.maker.let_a_view_go(view.texture);
                }
                self.maker.let_a_texture_go(made.texture.texture);
            }
            self.counts.let_go += 1;
        }
    }
}

#[cfg(test)]
pub(crate) mod made_up {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Call {
        Texture(u64),
        View { of: u64, view: u64 },
        ViewGone(u64),
        TextureGone(u64),
    }

    /// Hands out handles counted from 1 and notes every call.
    #[derive(Clone, Default)]
    pub struct MadeUpMaker {
        pub calls: Rc<RefCell<Vec<Call>>>,
        pub refuses_textures: Option<NoTargetTexture>,
        pub refuses_views: Option<NoViewOfATargetTexture>,
    }

    impl MadeUpMaker {
        fn next(&self) -> u64 {
            self.calls.borrow().len() as u64 + 1
        }
    }

    impl TargetTextureMaker for MadeUpMaker {
        fn texture(&self, _: &TargetTextureDescription) -> Result<MadeTexture, NoTargetTexture> {
            if let Some(why) = self.refuses_textures {
                return Err(why);
            }
            let handle = self.next();
            self.calls.borrow_mut().push(Call::Texture(handle));
            Ok(MadeTexture {
                texture: TextureHandle(handle),
                resource_id: 0x1000 + handle,
            })
        }

        unsafe fn view(&self, of: TextureHandle, _: &ViewOfATargetTexture) -> Result<MadeTexture, NoViewOfATargetTexture> {
            if let Some(why) = self.refuses_views {
                return Err(why);
            }
            let handle = self.next();
            self.calls.borrow_mut().push(Call::View { of: of.0, view: handle });
            Ok(MadeTexture {
                texture: TextureHandle(handle),
                resource_id: 0x1000 + handle,
            })
        }

        unsafe fn let_a_view_go(&self, view: TextureHandle) {
            self.calls.borrow_mut().push(Call::ViewGone(view.0));
        }

        unsafe fn let_a_texture_go(&self, texture: TextureHandle) {
            self.calls.borrow_mut().push(Call::TextureGone(texture.0));
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_stencil_plane_is_seen_of_the_depth_texture_that_has_it_and_of_no_other() {
        use TargetPixelFormat::{Colour, Depth, StencilInTheSecondComponent};
        use graphics_layer_metal::pixel_format::{ColourPixelFormat, DepthPixelFormat};
        let with_stencil = DepthPixelFormat::Depth32FloatStencil8;
        assert_eq!(
            may_be_seen_in(Depth(with_stencil), StencilInTheSecondComponent(with_stencil)),
            Ok(())
        );
        for (texture, view) in [
            (
                Depth(DepthPixelFormat::Depth32Float),
                StencilInTheSecondComponent(DepthPixelFormat::Depth32Float),
            ),
            (Depth(DepthPixelFormat::Depth32Float), StencilInTheSecondComponent(with_stencil)),
            (Colour(ColourPixelFormat::R8Uint), StencilInTheSecondComponent(with_stencil)),
        ] {
            assert_eq!(may_be_seen_in(texture, view), Err(NoView::ADepthTextureInAnotherFormat));
        }
    }

    use super::made_up::{Call, MadeUpMaker};
    use super::*;
    use graphics_layer_metal::pixel_format::{ColourPixelFormat, DepthPixelFormat};
    use graphics_layer_metal::target_texture::{StorageMode, TargetTextureMaking, TextureUsage};
    use graphics_layer_metal::texture_view::ViewTextureType;

    const GAMES: ResourceObject = ResourceObject(0x7000);
    const UNORM: TargetPixelFormat = TargetPixelFormat::Colour(ColourPixelFormat::Rgba8Unorm);
    const SRGB: TargetPixelFormat = TargetPixelFormat::Colour(ColourPixelFormat::Rgba8UnormSrgb);

    fn description() -> TargetTextureDescription {
        TargetTextureDescription {
            pixel_format: UNORM,
            texture_type: ViewTextureType::FlatArray,
            width: 8,
            height: 8,
            depth: 1,
            layer_count: 2,
            mip_count: 3,
            sample_count: 1,
            making: TargetTextureMaking {
                usage: TextureUsage::RENDER_TARGET,
                storage_mode: StorageMode::Private,
            },
        }
    }

    /// Every list recorded up to `run` has run and it is `now`: the textures hidden.
    fn hidden_when_run(book: &mut TargetTextures<MadeUpMaker>, run: Moment, now: Moment) -> Vec<TextureHandle> {
        book.let_go_what_has_run(run);
        let due = book.due_to_be_hidden(run);
        let hidden = due.textures().collect();
        book.is_hidden(due, now);
        hidden
    }

    fn book() -> (TargetTextures<MadeUpMaker>, MadeUpMaker) {
        let maker = MadeUpMaker::default();
        (TargetTextures::new(maker.clone()), maker)
    }

    #[test]
    fn a_texture_is_hidden_when_the_lists_of_its_giving_back_have_run_and_goes_when_those_of_its_hiding_have() {
        let (mut book, maker) = book();
        let made = book.a_texture_is_made(GAMES, &description(), Moment(1)).expect("made");
        assert_eq!(book.texture_of(GAMES).map(|(texture, _)| texture), Some(made));
        // (64 + 16 + 4) texels of four bytes, two layers.
        assert_eq!(book.counts().bytes_standing, 84 * 4 * 2);
        assert!(book.a_texture_is_given_back(GAMES, Moment(5)));
        assert!(book.texture_of(GAMES).is_none(), "no list recorded from now on is given it");
        assert_eq!(
            hidden_when_run(&mut book, Moment(4), Moment(4)),
            [],
            "a list recorded by then may still read it through a slot"
        );
        assert_eq!(hidden_when_run(&mut book, Moment(5), Moment(8)), [made.texture]);
        assert_eq!(hidden_when_run(&mut book, Moment(7), Moment(8)), [], "hidden once");
        assert_eq!(
            *maker.calls.borrow(),
            [Call::Texture(1)],
            "a list recorded before the hiding may have read the slot"
        );
        assert_eq!(book.counts().waiting_to_go, 1);
        book.let_go_what_has_run(Moment(8));
        assert_eq!(*maker.calls.borrow(), [Call::Texture(1), Call::TextureGone(1)]);
        assert!(!book.a_texture_is_given_back(GAMES, Moment(6)), "given back once");
        let counts = book.counts();
        assert_eq!(
            (
                counts.made,
                counts.given_back,
                counts.let_go,
                counts.standing,
                counts.bytes_standing
            ),
            (1, 1, 1, 0, 0)
        );
        assert_eq!(counts.most_bytes_standing, 84 * 4 * 2);
    }

    #[test]
    fn a_handle_shows_the_texture_or_a_view_from_its_first_level_in_its_format() {
        let (mut book, _) = book();
        let made = book.a_texture_is_made(GAMES, &description(), Moment(1)).expect("made");
        let of_the_texture = book.seen_by_its_handle(made.texture).expect("the texture");
        assert_eq!(
            (of_the_texture.pixel_format, of_the_texture.width, of_the_texture.sample_count),
            (UNORM, 8, 1)
        );
        let second_level = ViewOfATargetTexture {
            pixel_format: SRGB,
            texture_type: ViewTextureType::Flat,
            first_level: 1,
            level_count: 1,
            first_slice: 1,
            slice_count: 1,
        };
        let view = book.view(GAMES, second_level).expect("a view");
        let of_the_view = book.seen_by_its_handle(view.texture).expect("the view");
        assert_eq!(
            (
                of_the_view.pixel_format,
                of_the_view.texture_type,
                of_the_view.width,
                of_the_view.height
            ),
            (SRGB, ViewTextureType::Flat, 4, 4)
        );
        assert!(book.a_texture_is_given_back(GAMES, Moment(2)));
        assert_eq!(book.seen_by_its_handle(view.texture), None, "no list recorded from now on names it");
    }

    #[test]
    fn the_whole_texture_in_its_own_format_is_the_texture_and_in_another_one_view_made_once() {
        let (mut book, maker) = book();
        let made = book.a_texture_is_made(GAMES, &description(), Moment(1)).expect("made");
        assert_eq!(book.whole_in(GAMES, UNORM), Ok(made.texture));
        let view = book.whole_in(GAMES, SRGB).expect("a view");
        assert_ne!(view, made.texture);
        assert_eq!(book.whole_in(GAMES, SRGB), Ok(view), "the same view again");
        assert_eq!(*maker.calls.borrow(), [Call::Texture(1), Call::View { of: 1, view: 2 }]);
        assert_eq!((book.counts().views_made, book.counts().views_standing), (1, 1));
    }

    #[test]
    fn the_views_of_a_texture_go_with_it_and_before_it() {
        let (mut book, maker) = book();
        book.a_texture_is_made(GAMES, &description(), Moment(1)).expect("made");
        let one_level = ViewOfATargetTexture {
            pixel_format: UNORM,
            texture_type: ViewTextureType::Flat,
            first_level: 1,
            level_count: 1,
            first_slice: 1,
            slice_count: 1,
        };
        book.view(GAMES, one_level).expect("a view");
        book.whole_in(GAMES, SRGB).expect("a view");
        book.a_texture_is_given_back(GAMES, Moment(2));
        hidden_when_run(&mut book, Moment(2), Moment(2));
        book.let_go_what_has_run(Moment(2));
        assert_eq!(
            maker.calls.borrow()[3..],
            [Call::ViewGone(2), Call::ViewGone(3), Call::TextureGone(1)]
        );
    }

    #[test]
    fn a_format_of_another_texel_size_and_a_depth_texture_in_another_format_are_refused_unasked() {
        let (mut book, maker) = book();
        book.a_texture_is_made(GAMES, &description(), Moment(1)).expect("made");
        let wider = TargetPixelFormat::Colour(ColourPixelFormat::Rgba16Float);
        assert_eq!(book.whole_in(GAMES, wider), Err(NoView::AFormatOfAnotherTexelSize));
        let depth = TargetPixelFormat::Depth(DepthPixelFormat::Depth32Float);
        assert_eq!(book.whole_in(GAMES, depth), Err(NoView::ADepthTextureInAnotherFormat));
        assert_eq!(
            may_be_seen_in(depth, TargetPixelFormat::Colour(ColourPixelFormat::R32Float)),
            Err(NoView::ADepthTextureInAnotherFormat)
        );
        assert_eq!(may_be_seen_in(depth, depth), Ok(()));
        assert_eq!(book.whole_in(ResourceObject(1), UNORM), Err(NoView::NoTextureOfTheLayers));
        assert_eq!(maker.calls.borrow().len(), 1, "the maker was asked for the texture alone");
        assert_eq!(book.counts().no_view.values().sum::<u64>(), 3);
    }

    #[test]
    fn what_the_maker_refuses_is_counted_by_its_reason_and_nothing_stands() {
        let maker = MadeUpMaker {
            refuses_textures: Some(NoTargetTexture::RefusedByTheDevice),
            ..MadeUpMaker::default()
        };
        let mut book = TargetTextures::new(maker);
        assert_eq!(
            book.a_texture_is_made(GAMES, &description(), Moment(1)),
            Err(NoTargetTexture::RefusedByTheDevice)
        );
        assert!(book.texture_of(GAMES).is_none());
        assert_eq!(book.counts().not_made[&NoTargetTexture::RefusedByTheDevice], 1);

        let maker = MadeUpMaker {
            refuses_views: Some(NoViewOfATargetTexture::RefusedByTheDevice),
            ..MadeUpMaker::default()
        };
        let mut book = TargetTextures::new(maker);
        book.a_texture_is_made(GAMES, &description(), Moment(1)).expect("made");
        let refused = NoView::NotMade(NoViewOfATargetTexture::RefusedByTheDevice);
        assert_eq!(book.whole_in(GAMES, SRGB), Err(refused));
        assert_eq!(book.counts().no_view[&refused], 1);
    }

    #[test]
    fn a_texture_made_where_one_was_never_given_back_takes_its_place_and_the_one_before_goes() {
        let (mut book, maker) = book();
        let before = book.a_texture_is_made(GAMES, &description(), Moment(1)).expect("made");
        let after = book.a_texture_is_made(GAMES, &description(), Moment(3)).expect("made");
        assert_ne!(before, after);
        assert_eq!(book.texture_of(GAMES).map(|(texture, _)| texture), Some(after));
        assert_eq!(hidden_when_run(&mut book, Moment(3), Moment(3)), [before.texture]);
        book.let_go_what_has_run(Moment(3));
        assert_eq!(maker.calls.borrow().last(), Some(&Call::TextureGone(before.texture.0)));
        assert_eq!(book.counts().made_again_without_a_giving_back, 1);
    }
}
