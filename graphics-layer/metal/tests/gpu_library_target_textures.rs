//! The textures the GPU writes, made by the layer's native library through its one door: a
//! texture from its description, a view of one level of one slice in another format that a
//! pass draws into, six and twelve slices seen as a cube and as two, and each refusal. Small
//! bounded work only: a clear and a copy or two of at most sixty-four texels each.
#![cfg(all(feature = "gpu-tests", target_os = "macos"))]

use graphics_layer_metal::library_target_textures::{NoTargetTexture, NoViewOfATargetTexture, TargetTextureMaker, ViewOfATargetTexture};
use graphics_layer_metal::list::{BoxBytes, BufferBytes, Command, ListRecorder, TextureLevel};
use graphics_layer_metal::native_library::{Committed, NativeLibrary, Work};
use graphics_layer_metal::pass_list::PassListRecorder;
use graphics_layer_metal::pixel_format::{ColourPixelFormat, DepthPixelFormat, TargetPixelFormat};
use graphics_layer_metal::render_pass::{AtEnd, AtStart, ColourTarget, DepthTarget, PassTargets, TexturePart};
use graphics_layer_metal::target_texture::{RowsOfABuffer, StorageMode, TargetTextureDescription, TargetTextureMaking, TextureUsage};
use graphics_layer_metal::texture_view::ViewTextureType;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(2);
const SIDE: u32 = 8;
const ROW_BYTE_COUNT: u32 = 256;

fn colour_texture() -> TargetTextureDescription {
    TargetTextureDescription {
        pixel_format: TargetPixelFormat::Colour(ColourPixelFormat::Rgba8Unorm),
        texture_type: ViewTextureType::FlatArray,
        width: SIDE,
        height: SIDE,
        depth: 1,
        layer_count: 2,
        mip_count: 2,
        sample_count: 1,
        making: TargetTextureMaking {
            usage: TextureUsage::RENDER_TARGET.with(TextureUsage::SHADER_READ),
            storage_mode: StorageMode::Private,
        },
    }
}

fn one_level_of_one_slice(pixel_format: ColourPixelFormat, first_level: u32, first_slice: u32) -> ViewOfATargetTexture {
    ViewOfATargetTexture {
        pixel_format: TargetPixelFormat::Colour(pixel_format),
        texture_type: ViewTextureType::Flat,
        first_level,
        level_count: 1,
        first_slice,
        slice_count: 1,
    }
}

/// A pass clears the second level of the second slice through a view in the sRGB format; the
/// texture itself, read in its own format, holds the encoded value there.
#[test]
fn a_view_in_another_format_is_drawn_into_and_its_texture_holds_what_was_drawn() {
    let library = NativeLibrary::linked();
    let texture = library.texture(&colour_texture()).expect("a texture of two slices and two levels");
    assert_ne!(texture.resource_id, 0);
    // SAFETY: the texture was made above and is let go at the end.
    let view = unsafe { library.view(texture.texture, &one_level_of_one_slice(ColourPixelFormat::Rgba8UnormSrgb, 1, 1)) }
        .expect("a view of one level of one slice");
    assert!(view.resource_id != 0 && view.resource_id != texture.resource_id);

    let targets = PassTargets {
        colours: vec![Some(ColourTarget {
            part: TexturePart { texture: view.texture, mip_level: 0, layer: 0 },
            at_start: AtStart::Cleared([0.5, 0.5, 0.5, 1.0]),
            at_end: AtEnd::Stored,
        })],
        depth: None,
        array_length: 0,
    };
    let read_back = library.make_shared_buffer(u64::from(ROW_BYTE_COUNT * SIDE / 2)).expect("a buffer to copy into");
    let mut copy = ListRecorder::new();
    copy.record(Command::CopyTextureToBuffer {
        source: TextureLevel { texture: texture.texture, slice: 1, mip_level: 1 },
        source_origin: [0; 3],
        size: [SIDE / 2, SIDE / 2, 1],
        target: BoxBytes {
            bytes: BufferBytes { buffer: read_back.handle, first_byte: 0 },
            row_byte_count: ROW_BYTE_COUNT,
            image_byte_count: ROW_BYTE_COUNT * SIDE / 2,
        },
    });
    // SAFETY: the texture, its view and the buffer were made above, the texture and the
    // buffer are resident, and all are let go after the commit.
    let committed = unsafe { library.commit(&[Work::Pass(PassListRecorder::new(&targets).finish()), Work::Compute(copy.finish())]) };
    let Ok(Committed { commit, skipped_command_count: 0 }) = committed else { panic!("{committed:?}") };
    assert!(library.wait(commit, TIMEOUT));
    assert_eq!(library.progress().error, None);
    // SAFETY: the buffer's own bytes, which the GPU has finished writing.
    let texel = unsafe { read_back.bytes.as_ptr().cast::<[u8; 4]>().read_volatile() };
    // A half, encoded for sRGB: 0.7354 of 255.
    assert!(texel[3] == 255 && (187..=188).contains(&texel[0]) && texel[0] == texel[1] && texel[1] == texel[2], "{texel:?}");
    // SAFETY: made above; the lists that named them have run. The view goes before its texture.
    unsafe {
        library.let_a_view_go(view.texture);
        library.let_a_texture_go(texture.texture);
        library.give_back(read_back.handle.0);
    }
}

/// A texture of two slices and four samples a texel: a pass clears its second slice through a
/// view in the sRGB format and the whole of it in a layered pass, and the GPU reports no
/// error. NOT COMPARED: the texels. Metal copies no texture of samples into a buffer, and
/// the layer has no resolve (the game asks for none), so nothing here reads them back.
#[test]
fn a_texture_of_samples_and_a_view_of_one_slice_of_it_are_drawn_into() {
    let library = NativeLibrary::linked();
    let of_samples = TargetTextureDescription { mip_count: 1, sample_count: 4, ..colour_texture() };
    let texture = library.texture(&of_samples).expect("a texture of two slices and four samples");
    // SAFETY: the texture was made above and is let go at the end.
    let view = unsafe { library.view(texture.texture, &one_level_of_one_slice(ColourPixelFormat::Rgba8UnormSrgb, 0, 1)) }
        .expect("a view of one slice of samples");
    assert!(view.resource_id != 0 && view.resource_id != texture.resource_id);
    let as_a_cube = ViewOfATargetTexture {
        texture_type: ViewTextureType::Cube,
        slice_count: 2,
        ..one_level_of_one_slice(ColourPixelFormat::Rgba8Unorm, 0, 0)
    };
    // SAFETY: as above.
    assert_eq!(unsafe { library.view(texture.texture, &as_a_cube) }, Err(NoViewOfATargetTexture::OfATypeNotMade));
    let two_mips = TargetTextureDescription { sample_count: 4, ..colour_texture() };
    assert_eq!(library.texture(&two_mips), Err(NoTargetTexture::OfSamplesNotMade));

    let cleared = |handle, array_length| PassTargets {
        colours: vec![Some(ColourTarget {
            part: TexturePart { texture: handle, mip_level: 0, layer: 0 },
            at_start: AtStart::Cleared([0.5, 0.5, 0.5, 1.0]),
            at_end: AtEnd::Stored,
        })],
        depth: None,
        array_length,
    };
    let passes = [
        Work::Pass(PassListRecorder::new(&cleared(view.texture, 0)).finish()),
        Work::Pass(PassListRecorder::new(&cleared(texture.texture, 2)).finish()),
    ];
    // SAFETY: the texture and its view were made above, the texture is resident, and both
    // are let go after the commit.
    let committed = unsafe { library.commit(&passes) };
    let Ok(Committed { commit, skipped_command_count: 0 }) = committed else { panic!("{committed:?}") };
    assert!(library.wait(commit, TIMEOUT));
    assert_eq!(library.progress().error, None);
    // SAFETY: made above; the lists that named them have run. The view goes before its texture.
    unsafe {
        library.let_a_view_go(view.texture);
        library.let_a_texture_go(texture.texture);
    }
}

/// A volume programs write, eight by eight texels and four deep with two levels: a copy puts
/// sixteen texels into the second slice of depth of its second level, and a view of that
/// level alone, a volume itself, holds them there. A volume is seen as nothing but a volume,
/// and nothing with layers or samples is a volume.
#[test]
fn a_volume_is_made_as_deep_as_asked_and_a_view_of_one_level_of_it_is_a_volume() {
    const DEPTH: u32 = 4;
    let library = NativeLibrary::linked();
    let volume = TargetTextureDescription {
        texture_type: ViewTextureType::Volume,
        depth: DEPTH,
        layer_count: 1,
        making: TargetTextureMaking {
            usage: TextureUsage::SHADER_READ.with(TextureUsage::SHADER_WRITE).with(TextureUsage::PIXEL_FORMAT_VIEW),
            storage_mode: StorageMode::Private,
        },
        ..colour_texture()
    };
    assert_eq!(library.texture(&TargetTextureDescription { layer_count: 2, ..volume }), Err(NoTargetTexture::OfATypeNotMade));
    assert_eq!(library.texture(&TargetTextureDescription { depth: 0, ..volume }), Err(NoTargetTexture::OfAnExtentNotMade));
    assert_eq!(library.texture(&TargetTextureDescription { sample_count: 4, mip_count: 1, ..volume }), Err(NoTargetTexture::OfSamplesNotMade));
    assert_eq!(library.texture(&TargetTextureDescription { depth: DEPTH, ..colour_texture() }), Err(NoTargetTexture::OfATypeNotMade));
    let texture = library.texture(&volume).expect("a volume four deep");
    let second_level = ViewOfATargetTexture {
        texture_type: ViewTextureType::Volume,
        ..one_level_of_one_slice(ColourPixelFormat::Rgba8Unorm, 1, 0)
    };
    // SAFETY: the texture was made above and is let go at the end.
    let view = unsafe {
        assert_eq!(
            library.view(texture.texture, &one_level_of_one_slice(ColourPixelFormat::Rgba8Unorm, 1, 0)),
            Err(NoViewOfATargetTexture::OfATypeNotMade)
        );
        library.view(texture.texture, &second_level).expect("a view of the second level, a volume")
    };
    assert!(view.resource_id != 0 && view.resource_id != texture.resource_id);

    let half = SIDE / 2;
    let image_byte_count = ROW_BYTE_COUNT * half;
    let brought = library.make_shared_buffer(u64::from(image_byte_count)).expect("a buffer to copy from");
    let read_back = library.make_shared_buffer(u64::from(image_byte_count * DEPTH / 2)).expect("a buffer to copy into");
    let texel_of = |row: u32, column: u32| [row as u8 + 1, column as u8 + 1, 7, 255];
    for row in 0..half {
        for column in 0..half {
            // SAFETY: inside the buffer's own bytes, which no list reads yet.
            unsafe { brought.bytes.as_ptr().add((row * ROW_BYTE_COUNT + column * 4) as usize).cast::<[u8; 4]>().write_volatile(texel_of(row, column)) };
        }
    }
    let box_at = |buffer, image_byte_count| BoxBytes {
        bytes: BufferBytes { buffer, first_byte: 0 },
        row_byte_count: ROW_BYTE_COUNT,
        image_byte_count,
    };
    let mut into_the_volume = ListRecorder::new();
    into_the_volume.record(Command::CopyBufferToTexture {
        source: box_at(brought.handle, image_byte_count),
        size: [half, half, 1],
        target: TextureLevel { texture: texture.texture, slice: 0, mip_level: 1 },
        target_origin: [0, 0, 1],
    });
    let mut out_of_the_view = ListRecorder::new();
    out_of_the_view.record(Command::CopyTextureToBuffer {
        source: TextureLevel { texture: view.texture, slice: 0, mip_level: 0 },
        source_origin: [0; 3],
        size: [half, half, DEPTH / 2],
        target: box_at(read_back.handle, image_byte_count),
    });
    // SAFETY: the texture, its view and the buffers were made above, the texture and the
    // buffers are resident, and all are let go after the commit.
    let committed = unsafe { library.commit(&[Work::Compute(into_the_volume.finish()), Work::Compute(out_of_the_view.finish())]) };
    let Ok(Committed { commit, skipped_command_count: 0 }) = committed else { panic!("{committed:?}") };
    assert!(library.wait(commit, TIMEOUT));
    assert_eq!(library.progress().error, None);
    for row in 0..half {
        for column in 0..half {
            let place = (image_byte_count + row * ROW_BYTE_COUNT + column * 4) as usize;
            // SAFETY: inside the buffer's own bytes, which the GPU has finished writing.
            let texel = unsafe { read_back.bytes.as_ptr().add(place).cast::<[u8; 4]>().read_volatile() };
            assert_eq!(texel, texel_of(row, column), "row {row}, column {column} of the second slice of depth");
        }
    }
    // SAFETY: made above; the lists that named them have run. The view goes before its texture.
    unsafe {
        library.let_a_view_go(view.texture);
        library.let_a_texture_go(texture.texture);
        library.give_back(brought.handle.0);
        library.give_back(read_back.handle.0);
    }
}

/// The depth plane of a texture of depth with stencil leaves the texture as floats: a pass
/// clears it to a quarter, and a copy into a buffer brings sixty-four quarters. For the
/// pictures of the frame book, which read what a pass left in its depth target.
#[test]
fn the_depth_plane_of_a_depth_texture_with_stencil_is_copied_out_as_floats() {
    let library = NativeLibrary::linked();
    let description = TargetTextureDescription {
        pixel_format: TargetPixelFormat::Depth(DepthPixelFormat::Depth32FloatStencil8),
        texture_type: ViewTextureType::Flat,
        layer_count: 1,
        mip_count: 1,
        making: TargetTextureMaking { usage: TextureUsage::RENDER_TARGET, storage_mode: StorageMode::Private },
        ..colour_texture()
    };
    let texture = library.texture(&description).expect("a texture of depth with stencil");
    let targets = PassTargets {
        colours: Vec::new(),
        depth: Some(DepthTarget {
            part: TexturePart { texture: texture.texture, mip_level: 0, layer: 0 },
            depth_at_start: AtStart::Cleared(0.25),
            depth_at_end: AtEnd::Stored,
            stencil: Some((AtStart::Cleared(0), AtEnd::Stored)),
        }),
        array_length: 0,
    };
    let row_byte_count = SIDE * 4;
    let read_back = library.make_shared_buffer(u64::from(row_byte_count * SIDE)).expect("a buffer to copy into");
    let mut out_of_the_depth = ListRecorder::new();
    out_of_the_depth.record(Command::CopyTextureToBuffer {
        source: TextureLevel { texture: texture.texture, slice: 0, mip_level: 0 },
        source_origin: [0; 3],
        size: [SIDE, SIDE, 1],
        target: BoxBytes {
            bytes: BufferBytes { buffer: read_back.handle, first_byte: 0 },
            row_byte_count,
            image_byte_count: row_byte_count * SIDE,
        },
    });
    // SAFETY: the texture and the buffer were made above, are resident, and are let go
    // after the commit has run.
    let committed = unsafe { library.commit(&[Work::Pass(PassListRecorder::new(&targets).finish()), Work::Compute(out_of_the_depth.finish())]) };
    let Ok(Committed { commit, skipped_command_count: 0 }) = committed else { panic!("{committed:?}") };
    assert!(library.wait(commit, TIMEOUT));
    assert_eq!(library.progress().error, None);
    for texel in 0..(SIDE * SIDE) as usize {
        // SAFETY: inside the buffer's own bytes, which the GPU has finished writing.
        let depth = unsafe { read_back.bytes.as_ptr().add(texel * 4).cast::<f32>().read_volatile() };
        assert_eq!(depth, 0.25, "texel {texel}");
    }
    // SAFETY: made above; the lists that named them have run.
    unsafe {
        library.let_a_texture_go(texture.texture);
        library.give_back(read_back.handle.0);
    }
}

/// Nothing is made of what the texture does not have or was not made for.
#[test]
fn a_texture_or_a_view_that_cannot_be_is_refused_with_its_reason() {
    let library = NativeLibrary::linked();
    let no_texel = TargetTextureDescription { width: 0, ..colour_texture() };
    assert_eq!(library.texture(&no_texel), Err(NoTargetTexture::OfAnExtentNotMade));
    let too_many_mips = TargetTextureDescription { mip_count: 5, ..colour_texture() };
    assert_eq!(library.texture(&too_many_mips), Err(NoTargetTexture::OfAnExtentNotMade));
    let flat_with_two_layers = TargetTextureDescription { texture_type: ViewTextureType::Flat, ..colour_texture() };
    assert_eq!(library.texture(&flat_with_two_layers), Err(NoTargetTexture::OfATypeNotMade));

    let texture = library.texture(&colour_texture()).expect("a texture");
    let depth = TargetTextureDescription {
        pixel_format: TargetPixelFormat::Depth(DepthPixelFormat::Depth32Float),
        texture_type: ViewTextureType::Flat,
        layer_count: 1,
        mip_count: 1,
        making: TargetTextureMaking {
            usage: TextureUsage::RENDER_TARGET.with(TextureUsage::SHADER_READ),
            storage_mode: StorageMode::Private,
        },
        ..colour_texture()
    };
    let depth = library.texture(&depth).expect("a depth texture seen in its own format only");
    let srgb = ColourPixelFormat::Rgba8UnormSrgb;
    let two_slices_flat = ViewOfATargetTexture { slice_count: 2, ..one_level_of_one_slice(srgb, 0, 0) };
    let no_level = ViewOfATargetTexture { level_count: 0, ..one_level_of_one_slice(srgb, 0, 0) };
    let past_the_end = ViewOfATargetTexture { level_count: u32::MAX, ..one_level_of_one_slice(srgb, 1, 0) };
    // SAFETY: both textures were made above and are let go at the end.
    unsafe {
        use NoViewOfATargetTexture::{OfATextureSeenInItsFormatOnly, OfATypeNotMade, OutsideItsTexture};
        assert_eq!(library.view(texture.texture, &one_level_of_one_slice(srgb, 2, 0)), Err(OutsideItsTexture));
        assert_eq!(library.view(texture.texture, &one_level_of_one_slice(srgb, 0, 2)), Err(OutsideItsTexture));
        assert_eq!(library.view(texture.texture, &no_level), Err(OutsideItsTexture));
        assert_eq!(library.view(texture.texture, &past_the_end), Err(OutsideItsTexture));
        assert_eq!(library.view(texture.texture, &two_slices_flat), Err(OfATypeNotMade));
        assert_eq!(
            library.view(depth.texture, &one_level_of_one_slice(ColourPixelFormat::R32Float, 0, 0)),
            Err(OfATextureSeenInItsFormatOnly)
        );
        library.let_a_texture_go(depth.texture);
        library.let_a_texture_go(texture.texture);
    }
}

/// A flat texture of twelve layers is seen as a cube over its last six and as two cubes over
/// all twelve: what a pass clears in the tenth layer is the fourth face of the one and the
/// tenth face of the other. Six slices that do not make a cube are no view.
#[test]
fn six_slices_of_a_texture_in_layers_are_seen_as_a_cube_and_twelve_as_two() {
    const LAYER_CLEARED: u32 = 9;
    let library = NativeLibrary::linked();
    let twelve_layers = TargetTextureDescription { layer_count: 12, mip_count: 1, ..colour_texture() };
    let texture = library.texture(&twelve_layers).expect("a texture of twelve layers");
    let own = ColourPixelFormat::Rgba8Unorm;
    let seen_as = |texture_type, first_slice, slice_count| ViewOfATargetTexture {
        texture_type,
        slice_count,
        ..one_level_of_one_slice(own, 0, first_slice)
    };
    // SAFETY: the texture was made above and is let go at the end, after its views.
    let (layer, cube, cubes) = unsafe {
        assert_eq!(
            library.view(texture.texture, &seen_as(ViewTextureType::Cube, 0, 5)),
            Err(NoViewOfATargetTexture::OfATypeNotMade)
        );
        assert_eq!(
            library.view(texture.texture, &seen_as(ViewTextureType::CubeArray, 0, 8)),
            Err(NoViewOfATargetTexture::OfATypeNotMade)
        );
        (
            library.view(texture.texture, &one_level_of_one_slice(own, 0, LAYER_CLEARED)).expect("a view of one layer"),
            library.view(texture.texture, &seen_as(ViewTextureType::Cube, 6, 6)).expect("a cube over six slices"),
            library.view(texture.texture, &seen_as(ViewTextureType::CubeArray, 0, 12)).expect("two cubes over twelve slices"),
        )
    };
    assert!(cube.resource_id != 0 && cubes.resource_id != 0 && cube.resource_id != cubes.resource_id);

    let targets = PassTargets {
        colours: vec![Some(ColourTarget {
            part: TexturePart { texture: layer.texture, mip_level: 0, layer: 0 },
            at_start: AtStart::Cleared([1.0, 0.0, 1.0, 1.0]),
            at_end: AtEnd::Stored,
        })],
        depth: None,
        array_length: 0,
    };
    let image_byte_count = ROW_BYTE_COUNT * SIDE;
    let read_back = library.make_shared_buffer(u64::from(2 * image_byte_count)).expect("a buffer to copy into");
    let mut copies = ListRecorder::new();
    for (place, (seen, slice)) in [(cube.texture, LAYER_CLEARED - 6), (cubes.texture, LAYER_CLEARED)].into_iter().enumerate() {
        copies.record(Command::CopyTextureToBuffer {
            source: TextureLevel { texture: seen, slice, mip_level: 0 },
            source_origin: [0; 3],
            size: [SIDE, SIDE, 1],
            target: BoxBytes {
                bytes: BufferBytes { buffer: read_back.handle, first_byte: place as u64 * u64::from(image_byte_count) },
                row_byte_count: ROW_BYTE_COUNT,
                image_byte_count,
            },
        });
    }
    // SAFETY: the texture, its views and the buffer were made above, the texture and the
    // buffer are resident, and all are let go after the commit.
    let committed = unsafe { library.commit(&[Work::Pass(PassListRecorder::new(&targets).finish()), Work::Compute(copies.finish())]) };
    let Ok(Committed { commit, skipped_command_count: 0 }) = committed else { panic!("{committed:?}") };
    assert!(library.wait(commit, TIMEOUT));
    assert_eq!(library.progress().error, None);
    for place in 0..2 {
        // SAFETY: the buffer's own bytes, which the GPU has finished writing.
        let texel = unsafe { read_back.bytes.as_ptr().add(place * image_byte_count as usize).cast::<[u8; 4]>().read_volatile() };
        assert_eq!(texel, [255, 0, 255, 255], "seen as {}", ["a cube", "two cubes"][place]);
    }
    // SAFETY: made above; the lists that named them have run. The views go before their texture.
    unsafe {
        library.let_a_view_go(cubes.texture);
        library.let_a_view_go(cube.texture);
        library.let_a_view_go(layer.texture);
        library.let_a_texture_go(texture.texture);
        library.give_back(read_back.handle.0);
    }
}

/// A flat texture in rows of a buffer of the processor's, in every format a target of the game
/// can have: what a pass clears it to is in the buffer when the pass has run, a row at a time,
/// and nothing is written past its texels. A shape Metal has none of over a buffer is refused.
#[test]
fn a_texture_in_rows_of_a_buffer_is_drawn_into_the_buffer() {
    const FIRST_BYTE: u64 = 256;
    let library = NativeLibrary::linked();
    let byte_count = FIRST_BYTE + u64::from(ROW_BYTE_COUNT * SIDE);
    let in_rows_of = |buffer, pixel_format: ColourPixelFormat| TargetTextureDescription {
        pixel_format: TargetPixelFormat::Colour(pixel_format),
        texture_type: ViewTextureType::Flat,
        layer_count: 1,
        mip_count: 1,
        making: TargetTextureMaking {
            usage: match (pixel_format.programs_may_write(), pixel_format.may_have_atomic_operations()) {
                (true, true) => colour_texture().making.usage.with(TextureUsage::SHADER_WRITE).with(TextureUsage::SHADER_ATOMIC),
                (true, false) => colour_texture().making.usage.with(TextureUsage::SHADER_WRITE),
                (false, _) => colour_texture().making.usage,
            },
            storage_mode: StorageMode::InRowsOfABuffer(RowsOfABuffer {
                bytes: BufferBytes { buffer, first_byte: FIRST_BYTE },
                row_byte_count: u64::from(ROW_BYTE_COUNT),
            }),
        },
        ..colour_texture()
    };
    for pixel_format in ColourPixelFormat::ALL {
        let buffer = library.make_shared_buffer(byte_count).expect("a buffer");
        let described = in_rows_of(buffer.handle, pixel_format);
        let texture = library.texture(&described).unwrap_or_else(|why| panic!("{pixel_format:?}: {why:?}"));
        let targets = PassTargets {
            colours: vec![Some(ColourTarget {
                part: TexturePart { texture: texture.texture, mip_level: 0, layer: 0 },
                at_start: AtStart::Cleared([1.0; 4]),
                at_end: AtEnd::Stored,
            })],
            depth: None,
            array_length: 0,
        };
        // SAFETY: made above, the buffer resident, both let go after the commit.
        let committed = unsafe { library.commit(&[Work::Pass(PassListRecorder::new(&targets).finish())]) };
        let Ok(Committed { commit, skipped_command_count: 0 }) = committed else { panic!("{pixel_format:?}: {committed:?}") };
        assert!(library.wait(commit, TIMEOUT));
        assert_eq!(library.progress().error, None, "{pixel_format:?}");
        // SAFETY: the buffer's own bytes, which the GPU has finished writing.
        let bytes = unsafe { std::slice::from_raw_parts(buffer.bytes.as_ptr(), byte_count as usize) };
        let of_a_row = SIDE as usize * pixel_format.byte_count_of_a_texel() as usize;
        assert!(bytes[..FIRST_BYTE as usize].iter().all(|byte| *byte == 0), "{pixel_format:?}");
        for row in bytes[FIRST_BYTE as usize..].chunks(ROW_BYTE_COUNT as usize) {
            assert!(row[..of_a_row].iter().any(|byte| *byte != 0) && row[..of_a_row] == bytes[FIRST_BYTE as usize..][..of_a_row]);
            assert!(row[of_a_row..].iter().all(|byte| *byte == 0), "{pixel_format:?}: written past a row");
        }
        let two_mips = TargetTextureDescription { mip_count: 2, ..described };
        assert_eq!(library.texture(&two_mips), Err(NoTargetTexture::OfRowsNotMade));
        let too_high = TargetTextureDescription { height: SIDE + 1, ..described };
        assert_eq!(library.texture(&too_high), Err(NoTargetTexture::OfRowsNotMade));
        // SAFETY: made above; the list that named them has run. The texture goes before its buffer.
        unsafe {
            library.let_a_texture_go(texture.texture);
            library.give_back(buffer.handle.0);
        }
    }
}
