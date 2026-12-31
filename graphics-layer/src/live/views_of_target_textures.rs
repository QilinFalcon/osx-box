//! The views programs read and write of the textures the GPU writes, in the heap of views:
//! which texture of the layer's the record of such a view shows.
//!
//! - **Told by the device.** The game has the device write a record for every view; the
//!   device calls `a_view_is_written` with the resource, the words of the view's description
//!   and the record, before it tells the heap of views of the record. The resource is the
//!   object the device made; the game's texture that keeps it is known from the texture's
//!   making (`a_texture_stands`, told by `target_textures_of_the_layer`).
//! - **A view of memory at an address** has no resource: the game has the device write one
//!   for a view it builds of a texture beside the view the texture keeps. Its texture is the
//!   one whose view the game is building on that thread, and it is that texture's view where
//!   it names the texture's memory whole (`a_view_of_memory_is_written`); else it is
//!   refused with both sets of numbers.
//! - **What is shown** is the rule of `translation::views_for_programs`, and the texture or
//!   the view of it is the book's of the textures (`crate::target_textures`), which holds
//!   the view and lets it go with its texture.
//! - **An owner of textures in the heap** (`super::textures_in_the_heap`): each view of a
//!   texture, with the least level it lets be read, has a number, the same wherever the game
//!   makes that view again, and the entry of the number is said once, when the number is
//!   given. The record the heap hears being made right after the device's call is this
//!   owner's by that number.
//! - **When a texture goes** no view of it is given a number any more, and its numbers are
//!   kept by the layer's texture until the book of the textures says that every list recorded
//!   by then has run (`hide_the_views_of`): a list reads its slots when it runs. Then every
//!   number shows nothing, in every slot that still shows it; a number is given once, so a
//!   slot the game wrote anew shows another and is left alone.
//!
//! A view that is refused, and a view of anything that is no texture of the layer's, leaves
//! the record to the other owners: counted here by the reason where the texture is one of
//! these.
use super::target_textures_of_the_layer::{self as textures, NotShownToPrograms};
use super::textures_in_the_heap::the_entry_of_a_texture_is_now;
use crate::pass::bound::ResourceObject;
use crate::report::{StageReport, count_name_kept_once};
use crate::translation::views_for_programs::{ShownToPrograms, VIEW_WORD_COUNT};
use graphics_layer_metal::heap::HeapEntry;
use graphics_layer_metal::render_pass::TextureHandle;
use std::cell::Cell;
use std::collections::BTreeMap;
use graphics_layer_metal::fast_hash::{Map as HashMap};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

/// The name of the report, and of the owner in the heap of views.
pub const OWNER: &str = "the views of the textures the GPU writes";

/// Which textures stand, and the numbers of their views.
#[derive(Default)]
struct Views {
    /// The game's texture, by the object the device made for it.
    texture_of_the_object: HashMap<usize, ResourceObject>,
    /// By the game's texture: each view shown of it and its number.
    numbers: HashMap<usize, Vec<(ShownToPrograms, u64)>>,
    /// The game's texture of each of those numbers.
    texture_of_the_number: HashMap<u64, ResourceObject>,
    /// The layer's texture or view of each number, for whoever copies out of it.
    handles: HashMap<u64, TextureHandle>,
    /// By the layer's texture, for one the game's texture has gone of: the numbers its views
    /// still show in slots.
    numbers_of_gone: HashMap<TextureHandle, Vec<u64>>,
    numbers_given: u64,
    written: u64,
    not_shown: BTreeMap<NotShownToPrograms, u64>,
    /// Views of memory at an address built for a texture of these whose memory they are not.
    of_other_memory: u64,
    first_of_other_memory: Option<OfOtherMemory>,
}

impl Views {
    /// The game made `texture`, which keeps `object_of_the_device`.
    fn a_texture_stands(&mut self, object_of_the_device: usize, texture: ResourceObject) {
        if object_of_the_device != 0 {
            self.texture_of_the_object.insert(object_of_the_device, texture);
        }
    }

    /// No view of `texture` is given a number from now on; `of_the_layer` was the layer's
    /// texture for it, by which the numbers given are kept until they are hidden.
    fn a_texture_goes(&mut self, texture: ResourceObject, of_the_layer: TextureHandle) {
        self.texture_of_the_object.retain(|_, of| *of != texture);
        let views = self.numbers.remove(&texture.0).unwrap_or_default();
        let numbers: Vec<u64> = views.into_iter().map(|(_, number)| number).collect();
        for number in &numbers {
            self.handles.remove(number);
            self.texture_of_the_number.remove(number);
        }
        if !numbers.is_empty() {
            self.numbers_of_gone.insert(of_the_layer, numbers);
        }
    }

    /// The numbers the views of the layer's texture `of_the_layer` still show, once.
    fn numbers_to_hide(&mut self, of_the_layer: TextureHandle) -> Vec<u64> {
        self.numbers_of_gone.remove(&of_the_layer).unwrap_or_default()
    }

    /// The object the device made for `texture`; nothing where it is none of these.
    fn object_of(&self, texture: ResourceObject) -> Option<usize> {
        self.texture_of_the_object
            .iter()
            .find(|(_, of)| **of == texture)
            .map(|(object, _)| *object)
    }

    fn texture_of(&self, object_of_the_device: usize) -> Option<ResourceObject> {
        self.texture_of_the_object.get(&object_of_the_device).copied()
    }

    /// The number of `view` of `texture`, and whether it was given just now. Nothing where
    /// the texture went meanwhile.
    fn number_of(&mut self, texture: ResourceObject, view: ShownToPrograms, is_copied_out: bool) -> Option<(u64, bool)> {
        if !self.texture_of_the_object.values().any(|of| *of == texture) {
            return None;
        }
        let views = self.numbers.entry(texture.0).or_default();
        if let Some((_, number)) = views.iter().find(|(of, _)| *of == view) {
            return Some((*number, false));
        }
        self.numbers_given += 1;
        let number = match is_copied_out {
            true => self.numbers_given | OF_A_TEXTURE_COPIED_OUT,
            false => self.numbers_given,
        };
        views.push((view, number));
        self.texture_of_the_number.insert(number, texture);
        Some((number, true))
    }
}

/// In the number of a view: what programs write through it is copied out for the CPU
/// (`super::textures_the_cpu_reads`). Asked at every dispatch, so the number says it.
const OF_A_TEXTURE_COPIED_OUT: u64 = 1 << 63;

pub(super) fn is_of_a_texture_copied_out(number: u64) -> bool {
    number & OF_A_TEXTURE_COPIED_OUT != 0
}

static VIEWS: LazyLock<Mutex<Views>> = LazyLock::new(Mutex::default);

fn views() -> MutexGuard<'static, Views> {
    // Every call leaves the two maps whole before anything that could panic.
    VIEWS.lock().unwrap_or_else(PoisonError::into_inner)
}

thread_local! {
    /// The record the device is writing on this thread for a view of a texture of these,
    /// and the number of that view.
    static BEING_WRITTEN: Cell<Option<(u64, u64)>> = const { Cell::new(None) };
}

/// The game made `texture`, the layer made its own for it, and `object_of_the_device` is
/// what the game's texture keeps of the device's making.
pub(super) fn a_texture_stands(object_of_the_device: usize, texture: ResourceObject) {
    views().a_texture_stands(object_of_the_device, texture);
}

/// The game gives `texture` back, or makes one in its place, and `of_the_layer` was the
/// layer's for it. To be called before the book of the textures takes that one out.
pub(super) fn a_texture_goes(texture: ResourceObject, of_the_layer: TextureHandle) {
    views().a_texture_goes(texture, of_the_layer);
}

/// Every list recorded when these textures of the layer's went has run: no slot shows a view
/// of one when this returns.
pub(super) fn hide_the_views_of(of_the_layer: impl Iterator<Item = TextureHandle>) {
    for texture in of_the_layer {
        let numbers = views().numbers_to_hide(texture);
        for number in numbers {
            the_entry_of_a_texture_is_now(OWNER, number, None);
        }
    }
}

/// What came of a view the device wrote, for whoever says why its record is nobody's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameOfAView {
    HasANumber,
    /// The resource is none this owner was told a texture of the layer's stands for.
    OnNoTextureOfTheLayers,
    Refused(NotShownToPrograms),
    /// The game's texture went between the device's call and the giving of the number.
    ItsTextureWent,
    /// A view of memory at an address, built for a texture of these whose memory it is not.
    OfOtherMemory(OfOtherMemory),
}

/// Memory with a texture in it, as the game says it to the device: where it starts and
/// what lies there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryOfATexture {
    pub address: u64,
    pub width: u64,
    pub height: u32,
    /// The slices of a volume, the layers of any other texture.
    pub depth_or_layer_count: u32,
    pub level_count: u32,
    pub is_a_volume: bool,
}

/// The memory a view names and the memory of the texture it was built for, which differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OfOtherMemory {
    pub of_the_view: MemoryOfATexture,
    pub of_the_texture: MemoryOfATexture,
}

impl OfOtherMemory {
    pub fn in_words(&self) -> String {
        let said = |of: &MemoryOfATexture| {
            format!(
                "at {:#x}, {} x {} x {}{}, {} levels",
                of.address,
                of.width,
                of.height,
                of.depth_or_layer_count,
                if of.is_a_volume { " deep" } else { " layers" },
                of.level_count
            )
        };
        format!(
            "REFUSED: a view of memory that is not its texture's: the view {}; the texture {}",
            said(&self.of_the_view),
            said(&self.of_the_texture)
        )
    }
}

/// A view of memory at an address is a view of the texture it was built for where it names
/// that texture's memory whole: the same first byte and the same texels. Which of them a
/// program finds, and in which format, is the view's own description
/// (`translation::views_for_programs`), as for a view on a resource.
fn is_the_memory_of(of_the_view: MemoryOfATexture, of_the_texture: MemoryOfATexture) -> Result<(), OfOtherMemory> {
    if of_the_view == of_the_texture {
        Ok(())
    } else {
        Err(OfOtherMemory {
            of_the_view,
            of_the_texture,
        })
    }
}

impl CameOfAView {
    pub fn in_words(self) -> String {
        match self {
            Self::HasANumber => "a view of a texture of theirs, with its number".to_string(),
            Self::OnNoTextureOfTheLayers => "on no texture of theirs".to_string(),
            Self::Refused(why) => format!("REFUSED: {}", why.in_words()),
            Self::ItsTextureWent => "its texture went while the view was made".to_string(),
            Self::OfOtherMemory(which) => which.in_words(),
        }
    }
}

/// The device is writing the record at `record` for a view on `resource`, the object it
/// made, or on none (0); `description` is the words the game handed it, or none, and
/// `written` whether programs write through the view. To be called for every view on a
/// resource, before the heap of views is told of the record.
pub fn a_view_is_written(record: u64, resource: usize, description: Option<&[u32; VIEW_WORD_COUNT]>, written: bool) -> CameOfAView {
    BEING_WRITTEN.set(None);
    let Some(texture) = views().texture_of(resource) else {
        return CameOfAView::OnNoTextureOfTheLayers;
    };
    a_view_of_a_texture_is_written(record, texture, description, written)
}

/// The device is writing the record at `record` for a view of the memory `of_the_view`,
/// with no resource: the game does so for a view it builds of a texture beside the one the
/// texture keeps (in run 24: the textures programs write as whole numbers of 32 bits, read
/// through a second view as floats with a shared exponent). The texture is the one whose
/// view the game is building on this thread (`streamed_texture_calls`); where that is a
/// texture of these and the view names its memory whole, the view is of the layer's texture
/// like any other, with a number that goes with the texture. `memory_of`: the memory of the
/// object the device made. To be called for every such view of a texture, before the heap
/// of views is told of the record.
pub fn a_view_of_memory_is_written(
    record: u64,
    of_the_view: MemoryOfATexture,
    description: &[u32; VIEW_WORD_COUNT],
    written: bool,
    memory_of: impl FnOnce(usize) -> MemoryOfATexture,
) -> CameOfAView {
    BEING_WRITTEN.set(None);
    let built_for = super::streamed_texture_calls::texture_of_the_view_being_built();
    let Some((texture, object)) = built_for.and_then(|texture| Some((texture, views().object_of(texture)?))) else {
        return CameOfAView::OnNoTextureOfTheLayers;
    };
    if let Err(other) = is_the_memory_of(of_the_view, memory_of(object)) {
        let mut views = views();
        views.of_other_memory += 1;
        views.first_of_other_memory.get_or_insert(other);
        return CameOfAView::OfOtherMemory(other);
    }
    a_view_of_a_texture_is_written(record, texture, Some(description), written)
}

fn a_view_of_a_texture_is_written(
    record: u64,
    texture: ResourceObject,
    description: Option<&[u32; VIEW_WORD_COUNT]>,
    written: bool,
) -> CameOfAView {
    // Not under the lock of the views: the textures have their own.
    let shown = textures::shown_to_programs(texture, description, written);
    let is_copied_out = super::textures_the_cpu_reads::is_copied_out(texture);
    let mut views = views();
    views.written += 1;
    let (view, made) = match shown {
        Ok(shown) => shown,
        Err(why) => {
            *views.not_shown.entry(why).or_default() += 1;
            return CameOfAView::Refused(why);
        }
    };
    let Some((number, given_just_now)) = views.number_of(texture, view, is_copied_out) else {
        return CameOfAView::ItsTextureWent;
    };
    if given_just_now {
        views.handles.insert(number, made.texture);
    }
    drop(views);
    if given_just_now {
        let entry = HeapEntry {
            address: 0,
            texture_id: made.resource_id,
            metadata: u64::from(view.least_level_bits),
        };
        the_entry_of_a_texture_is_now(OWNER, number, Some(entry));
    }
    BEING_WRITTEN.set(Some((record, number)));
    CameOfAView::HasANumber
}

/// For the heap of views: the number of the view whose record lies at `record`. Nothing
/// unless the device's last call on this thread was for that record and a view of these.
pub fn texture_of_the_record(record: u64) -> Option<u64> {
    let (of, number) = BEING_WRITTEN.take()?;
    (of == record).then_some(number)
}

/// The numbers of the views programs have of the game's texture `texture`, now.
pub(super) fn numbers_of_the_views_of(texture: ResourceObject) -> Vec<u64> {
    let views = views();
    let of_the_texture = views.numbers.get(&texture.0).map(Vec::as_slice).unwrap_or_default();
    of_the_texture.iter().map(|(_, number)| *number).collect()
}

/// The game's textures whose views have the numbers `numbers`, one for each number.
pub(super) fn textures_of_the_numbers(numbers: &[u64]) -> Vec<ResourceObject> {
    let views = views();
    numbers.iter().filter_map(|number| views.texture_of_the_number.get(number).copied()).collect()
}

/// The layer's texture, or view of one, that the view with the number `number` shows;
/// nothing once its texture went. For the pictures of the frame book.
pub(super) fn texture_of_the_number(number: u64) -> Option<TextureHandle> {
    views().handles.get(&number).copied()
}

/// The game's texture that the views with the numbers `numbers` show, each in its place, and
/// the levels and slices of it the view names (first and count of each): the texture is the
/// same for every view of one. Nothing for a number whose texture went.
pub(super) fn parts_of_textures_of_the_game_of(numbers: impl Iterator<Item = u64>) -> Vec<Option<(ResourceObject, [u32; 2], [u32; 2])>> {
    let views = views();
    numbers
        .map(|number| {
            let texture = *views.texture_of_the_number.get(&number)?;
            let (shown, _) = views.numbers.get(&texture.0)?.iter().find(|(_, of)| *of == number)?;
            let view = shown.view;
            Some((texture, [view.first_level, view.level_count], [view.first_slice, view.slice_count]))
        })
        .collect()
}

pub fn report() -> StageReport {
    let views = views();
    let mut counts = vec![
        ("views the device wrote of textures of the layer", views.written),
        ("numbers given: one for each view of a texture", views.numbers_given),
        ("views standing now", views.numbers.values().map(|of| of.len() as u64).sum()),
    ];
    counts.extend(
        views
            .not_shown
            .iter()
            .map(|(why, count)| (count_name_kept_once(format!("REFUSED: {}", why.in_words())), *count)),
    );
    counts.push((
        "REFUSED: views of memory at an address that is not the memory of the texture they were built for",
        views.of_other_memory,
    ));
    StageReport {
        name: OWNER.to_string(),
        counts,
        first_difference: views.first_of_other_memory.map(|first| format!("the first: {}", first.in_words())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use graphics_layer_metal::library_target_textures::ViewOfATargetTexture;
    use graphics_layer_metal::pixel_format::{ColourPixelFormat, TargetPixelFormat};
    use graphics_layer_metal::texture_view::ViewTextureType;

    const TEXTURE: ResourceObject = ResourceObject(0x5000);
    const OBJECT: usize = 0x9000;
    /// The layer's texture for `TEXTURE`.
    const OF_THE_LAYER: TextureHandle = TextureHandle(0x77);

    fn view_of_level(first_level: u32) -> ShownToPrograms {
        let view = ViewOfATargetTexture {
            pixel_format: TargetPixelFormat::Colour(ColourPixelFormat::Rgba8Unorm),
            texture_type: ViewTextureType::Flat,
            first_level,
            level_count: 1,
            first_slice: 0,
            slice_count: 1,
        };
        ShownToPrograms { view, least_level_bits: 0 }
    }

    #[test]
    fn a_view_of_memory_is_its_textures_where_the_first_byte_and_the_texels_are_the_same() {
        let of_the_texture = MemoryOfATexture {
            address: 0xcc_626b_0000,
            width: 32,
            height: 32,
            depth_or_layer_count: 6,
            level_count: 1,
            is_a_volume: false,
        };
        assert_eq!(is_the_memory_of(of_the_texture, of_the_texture), Ok(()));
        let others = [
            MemoryOfATexture {
                address: 0xcc_626b_1000,
                ..of_the_texture
            },
            MemoryOfATexture {
                width: 16,
                ..of_the_texture
            },
            MemoryOfATexture {
                height: 16,
                ..of_the_texture
            },
            MemoryOfATexture {
                depth_or_layer_count: 1,
                ..of_the_texture
            },
            MemoryOfATexture {
                level_count: 2,
                ..of_the_texture
            },
            MemoryOfATexture {
                is_a_volume: true,
                ..of_the_texture
            },
        ];
        for of_the_view in others {
            assert_eq!(
                is_the_memory_of(of_the_view, of_the_texture),
                Err(OfOtherMemory {
                    of_the_view,
                    of_the_texture
                })
            );
        }
        assert_eq!(
            OfOtherMemory {
                of_the_view: others[0],
                of_the_texture
            }
            .in_words(),
            "REFUSED: a view of memory that is not its texture's: the view at 0xcc626b1000, 32 x 32 x 6 layers, 1 levels; the texture \
             at 0xcc626b0000, 32 x 32 x 6 layers, 1 levels"
        );
    }

    #[test]
    fn the_object_of_a_texture_is_the_one_it_stands_on_and_none_once_it_went() {
        let mut views = Views::default();
        views.a_texture_stands(OBJECT, TEXTURE);
        assert_eq!(views.object_of(TEXTURE), Some(OBJECT));
        assert_eq!(views.object_of(ResourceObject(0x5008)), None);
        views.a_texture_goes(TEXTURE, OF_THE_LAYER);
        assert_eq!(views.object_of(TEXTURE), None);
    }

    #[test]
    fn a_view_of_memory_built_for_no_texture_of_these_is_left_to_the_others() {
        // Outside the game's building of a view nothing says whose the memory is.
        let memory = MemoryOfATexture {
            address: 0x7000,
            width: 4,
            height: 4,
            depth_or_layer_count: 1,
            level_count: 1,
            is_a_volume: false,
        };
        BEING_WRITTEN.set(Some((0x7700, 4)));
        let came = a_view_of_memory_is_written(0x7708, memory, &[0; VIEW_WORD_COUNT], false, |_| unreachable!("no object is asked"));
        assert_eq!(came, CameOfAView::OnNoTextureOfTheLayers);
        assert_eq!(texture_of_the_record(0x7700), None, "the note of the view before is gone");
    }

    #[test]
    fn a_view_made_again_has_the_number_it_had_and_another_view_another() {
        let mut views = Views::default();
        views.a_texture_stands(OBJECT, TEXTURE);
        assert_eq!(views.texture_of(OBJECT), Some(TEXTURE));
        assert_eq!(views.number_of(TEXTURE, view_of_level(0), false), Some((1, true)));
        assert_eq!(views.number_of(TEXTURE, view_of_level(1), false), Some((2, true)));
        assert_eq!(views.number_of(TEXTURE, view_of_level(0), false), Some((1, false)));
    }

    #[test]
    fn the_same_part_with_another_least_level_is_another_number() {
        let mut views = Views::default();
        views.a_texture_stands(OBJECT, TEXTURE);
        let from_the_second = ShownToPrograms {
            least_level_bits: 1.0f32.to_bits(),
            ..view_of_level(0)
        };
        assert_eq!(views.number_of(TEXTURE, view_of_level(0), false), Some((1, true)));
        assert_eq!(views.number_of(TEXTURE, from_the_second, false), Some((2, true)));
    }

    #[test]
    fn a_texture_that_goes_is_known_by_no_object_and_its_numbers_are_kept_by_the_layers_texture_until_hidden() {
        let mut views = Views::default();
        views.a_texture_stands(OBJECT, TEXTURE);
        views.number_of(TEXTURE, view_of_level(0), false);
        views.number_of(TEXTURE, view_of_level(1), false);
        views.a_texture_goes(TEXTURE, OF_THE_LAYER);
        assert_eq!(views.texture_of(OBJECT), None);
        // A view asked for while the texture went gets no number.
        assert_eq!(views.number_of(TEXTURE, view_of_level(0), false), None);
        assert_eq!(views.numbers_to_hide(TextureHandle(0x78)), vec![], "another texture of the layer's");
        assert_eq!(views.numbers_to_hide(OF_THE_LAYER), vec![1, 2]);
        assert_eq!(views.numbers_to_hide(OF_THE_LAYER), vec![], "hidden once");
    }

    #[test]
    fn a_texture_made_where_one_never_went_starts_with_new_numbers() {
        let mut views = Views::default();
        views.a_texture_stands(OBJECT, TEXTURE);
        views.number_of(TEXTURE, view_of_level(0), false);
        views.a_texture_goes(TEXTURE, OF_THE_LAYER);
        views.a_texture_stands(0x9100, TEXTURE);
        assert_eq!(views.texture_of(OBJECT), None);
        assert_eq!(views.number_of(TEXTURE, view_of_level(0), false), Some((2, true)));
    }

    #[test]
    fn a_texture_without_an_object_of_the_device_is_found_by_none() {
        let mut views = Views::default();
        views.a_texture_stands(0, TEXTURE);
        assert_eq!(views.texture_of(0), None);
    }

    #[test]
    fn a_record_is_the_owners_once_and_only_the_one_the_device_wrote_last() {
        BEING_WRITTEN.set(Some((0x7700, 4)));
        assert_eq!(texture_of_the_record(0x7708), None);
        // Asked for another record, the note is gone: it was of the call before.
        assert_eq!(texture_of_the_record(0x7700), None);
        BEING_WRITTEN.set(Some((0x7700, 4)));
        assert_eq!(texture_of_the_record(0x7700), Some(4));
        assert_eq!(texture_of_the_record(0x7700), None);
    }

    #[test]
    fn a_view_on_no_texture_of_these_leaves_no_note() {
        BEING_WRITTEN.set(Some((0x7700, 4)));
        a_view_is_written(0x7700, 0x1234_5678, None, false);
        assert_eq!(texture_of_the_record(0x7700), None);
    }

    #[test]
    fn the_number_of_a_view_says_whether_its_texture_is_copied_out() {
        let mut views = Views::default();
        views.a_texture_stands(OBJECT, TEXTURE);
        let (number, _) = views.number_of(TEXTURE, view_of_level(0), true).expect("it stands");
        assert!(is_of_a_texture_copied_out(number));
        assert_eq!(views.texture_of_the_number.get(&number), Some(&TEXTURE));
        let (other, _) = views.number_of(TEXTURE, view_of_level(1), false).expect("it stands");
        assert!(!is_of_a_texture_copied_out(other));
    }
}
