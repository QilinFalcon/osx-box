//! `xg_xs`: the console's library that says where the texels of a texture lie. An object of
//! it stands for one texture.
use super::texture_layout::{NotCopied, TextureLayout, layout_of_the_consoles_choice};
use crate::refusals::{give_up, refuse};
use crate::xbox_system::answers::{Method, Object, table};
use crate::xbox_system::codes::{Code, DONE, WRONG_ARGUMENT};
use graphics_layer::platform::resource_description::ResourceDescription;
use std::ffi::c_void;

#[repr(C)]
struct TextureComputer {
    methods: Object,
    planes: Vec<TextureLayout>,
}

/// Unlike other objects of the console this one has no way to ask for another interface, so
/// its methods begin with the two that count its holders. The game holds it once.
static METHODS: [Method; 12] = table(&[
    (0x0, Method(hold as *const c_void)),
    (0x8, Method(release as *const c_void)),
    (0x10, Method(give_layout as *const c_void)),
    (0x30, Method(give_offset_of_a_texel as *const c_void)),
    (0x40, Method(copy_into_a_level as *const c_void)),
    (0x48, Method(copy_out_of_a_level as *const c_void)),
    (0x50, Method(give_tiles as *const c_void)),
]);

const MOST_LEVELS: usize = 15;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct LevelOfTheConsole {
    byte_count: u64,
    byte_offset: u64,
    bytes_of_a_slice: u64,
    elements_in_a_row: u32,
    row_byte_count: u32,
    _not_read: [u64; 10],
}

/// The game reads the first plane, and the second of a format with stencil (14555e9e0).
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct PlaneOfTheConsole {
    _not_read: [u64; 2],
    bytes_of_a_layer: u64,
    _not_read_either: [u64; 4],
    levels: [LevelOfTheConsole; MOST_LEVELS],
}

const PLANES_BEGIN: usize = 0x18;
/// The game makes room for as many.
const MOST_PLANES: usize = 4;
const _: () = assert!(size_of::<LevelOfTheConsole>() == 0x70 && std::mem::offset_of!(PlaneOfTheConsole, levels) == 0x38);
const _: () = assert!(size_of::<PlaneOfTheConsole>() == 0x6C8);

/// `D3D12_PACKED_MIP_INFO`.
#[repr(C)]
struct SharedTiles {
    own_level_count: u8,
    shared_level_count: u8,
    tile_count: u32,
    first_tile: u32,
}

/// `D3D12_TILE_SHAPE`.
#[repr(C)]
struct TileShape {
    width: u32,
    height: u32,
    depth: u32,
}

/// `D3D12_SUBRESOURCE_TILING`.
#[repr(C)]
struct TilesOfASubresource {
    width: u32,
    height: u16,
    depth: u16,
    first_tile: u32,
}

/// # Safety
/// `description` is a whole description; `out` is the game's variable.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XGCreateTextureComputer(description: *const u32, out: *mut *mut c_void) -> Code {
    // SAFETY: as the caller says.
    let description = unsafe { ResourceDescription::read(description) };
    match TextureLayout::of_each_plane(&description) {
        Ok(planes) => {
            let computer = Box::new(TextureComputer { methods: Object::of(&METHODS), planes });
            // SAFETY: as above.
            unsafe { out.write(Box::into_raw(computer).cast()) };
            DONE
        }
        Err(why) => {
            refuse("XGCreateTextureComputer", why);
            WRONG_ARGUMENT
        }
    }
}

/// # Safety
/// As above.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XGSuggestSwizzleMode(description: *const u32, _flags: u32, out: *mut u32) -> Code {
    // SAFETY: as the caller says.
    unsafe { out.write(layout_of_the_consoles_choice(&ResourceDescription::read(description))) };
    DONE
}

extern "system" fn hold(_: *const TextureComputer) -> u32 {
    crate::refusals::refuse("XGTextureAddressComputer::AddRef", "the game was not seen to hold it twice");
    1
}

unsafe extern "system" fn release(computer: *mut TextureComputer) -> u32 {
    // SAFETY: the game's one hold of it.
    drop(unsafe { Box::from_raw(computer) });
    0
}

fn plane_of_the_console(layout: &TextureLayout) -> PlaneOfTheConsole {
    let mut plane = PlaneOfTheConsole { bytes_of_a_layer: layout.bytes_of_a_layer(), ..Default::default() };
    for (number, place) in plane.levels.iter_mut().enumerate() {
        if let Some(level) = layout.level(number as u32) {
            *place = LevelOfTheConsole {
                byte_count: level.byte_count,
                byte_offset: level.byte_offset,
                bytes_of_a_slice: level.byte_count,
                elements_in_a_row: level.row_byte_count / layout.element_byte_count(),
                row_byte_count: level.row_byte_count,
                ..Default::default()
            };
        }
    }
    plane
}

unsafe extern "system" fn give_layout(computer: *const TextureComputer, out: *mut u8) -> Code {
    // SAFETY: an object of ours; `out` is a whole layout of the game's.
    unsafe {
        out.write_bytes(0, PLANES_BEGIN + MOST_PLANES * size_of::<PlaneOfTheConsole>());
        for (number, layout) in (&(*computer).planes).iter().enumerate() {
            if layout.level(0).is_none() {
                refuse("XGTextureAddressComputer::GetResourceLayout", "the levels of a volume in deep blocks lie in no one piece");
            }
            out.add(PLANES_BEGIN).cast::<PlaneOfTheConsole>().add(number).write(plane_of_the_console(layout));
        }
    }
    DONE
}

/// `memory` holds the whole texture; `rows` one level of one layer, row after row, or of a
/// volume, slice after slice.
unsafe extern "system" fn copy_into_a_level(
    computer: *const TextureComputer,
    memory: *mut u8,
    _flags: u32,
    subresource: u32,
    rows: *const u8,
    row_byte_count: u32,
    slice_byte_count: u32,
) -> Code {
    // SAFETY: an object of ours, and the game's memory as large as it says.
    unsafe {
        let layout = &(&(*computer).planes)[0];
        let (layer, level) = (subresource / layout.level_count(), subresource % layout.level_count());
        let put = |to: u64, from: u64, count| std::ptr::copy_nonoverlapping(rows.add(from as usize), memory.add(to as usize), count);
        match layout.place_rows(level, layer, row_byte_count, slice_byte_count, put) {
            Ok(()) => DONE,
            Err(why) => {
                refuse("XGTextureAddressComputer::CopyIntoSubresource", why);
                WRONG_ARGUMENT
            }
        }
    }
}

/// The other way round.
unsafe extern "system" fn copy_out_of_a_level(
    computer: *const TextureComputer,
    rows: *mut u8,
    _flags: u32,
    subresource: u32,
    _more_flags: u32,
    memory: *const u8,
    row_byte_count: u32,
    slice_byte_count: u32,
) -> Code {
    // SAFETY: an object of ours, and the game's memory as large as it says.
    unsafe {
        let layout = &(&(*computer).planes)[0];
        let (layer, level) = (subresource / layout.level_count(), subresource % layout.level_count());
        let take = |from: u64, to: u64, count| std::ptr::copy_nonoverlapping(memory.add(from as usize), rows.add(to as usize), count);
        match layout.place_rows(level, layer, row_byte_count, slice_byte_count, take) {
            Ok(()) => DONE,
            Err(why) => {
                refuse("XGTextureAddressComputer::CopyFromSubresource", why);
                WRONG_ARGUMENT
            }
        }
    }
}

/// The offset in bytes of an element, of a texture the processor reads. The game adds it to an
/// address whatever it is, so there is no answer for one that is not known. It asks for the
/// first sample and for no place of bits inside the element.
unsafe extern "system" fn give_offset_of_a_texel(
    computer: *const TextureComputer,
    plane: u32,
    level: u32,
    x: u64,
    y: u32,
    slice: u32,
    _sample: u32,
    _place_of_bits: *mut u32,
) -> u64 {
    // SAFETY: an object of ours.
    let planes = unsafe { &(*computer).planes };
    let layout = planes.get(plane as usize).ok_or(NotCopied::NoSuchPlane);
    layout
        .and_then(|layout| layout.offset_of(level, slice, x as u32, y))
        .unwrap_or_else(|why| give_up("XGTextureAddressComputer::GetTexelElementOffsetBytes", why))
}

/// The words of `ID3D12Device::GetResourceTiling`.
unsafe extern "system" fn give_tiles(
    computer: *const TextureComputer,
    tile_count: *mut u32,
    shared: *mut SharedTiles,
    shape: *mut TileShape,
    subresource_count: *mut u32,
    first_subresource: u32,
    subresources: *mut TilesOfASubresource,
) {
    // SAFETY: an object of ours; the game's variables, and room for as many as it says.
    unsafe {
        let layout = &(&(*computer).planes)[0];
        let Some(tiles) = layout.tiles() else {
            refuse("XGTextureAddressComputer::GetResourceTiling", "the texture's blocks are no tiles");
            return;
        };
        tile_count.write(tiles.count);
        shared.write(SharedTiles {
            own_level_count: tiles.own_count as u8,
            shared_level_count: tiles.shared_count as u8,
            tile_count: u32::from(tiles.shared_count > 0),
            first_tile: 0,
        });
        shape.write(TileShape { width: tiles.width, height: tiles.height, depth: 1 });
        let there = (layout.level_count() * layout.layer_count()).saturating_sub(first_subresource);
        let count = subresource_count.read().min(there);
        subresource_count.write(count);
        for number in 0..count {
            let subresource = first_subresource + number;
            let (layer, level) = (subresource / layout.level_count(), subresource % layout.level_count());
            // `D3D12_PACKED_TILE`: a level that shares has no tiles to name.
            let none = TilesOfASubresource { width: 0, height: 0, depth: 0, first_tile: u32::MAX };
            let of = layout.tiles_of(level, layer);
            subresources.add(number as usize).write(of.map_or(none, |of| TilesOfASubresource {
                width: of.across,
                height: of.down as u16,
                depth: 1,
                first_tile: of.first,
            }));
        }
    }
}
