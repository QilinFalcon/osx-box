use super::*;
use graphics_layer_metal::native_library::Work;
use graphics_layer_metal::pass_list::PassListRecorder;
use graphics_layer_metal::pixel_format::{ColourPixelFormat, DepthPixelFormat};
use graphics_layer_metal::render_pass::{AtEnd, AtStart, ColourTarget, DepthTarget, PassTargets};

const COLOUR: TextureHandle = TextureHandle(0x70);
const DEPTH: TextureHandle = TextureHandle(0x71);

fn seen(handle: TextureHandle) -> Option<SeenByAHandle> {
    let of = |pixel_format| SeenByAHandle {
        pixel_format,
        texture_type: ViewTextureType::Flat,
        width: 4,
        height: 2,
        depth: 1,
        sample_count: 1,
    };
    match handle {
        COLOUR => Some(of(TargetPixelFormat::Colour(ColourPixelFormat::Rgba16Float))),
        DEPTH => Some(of(TargetPixelFormat::Depth(DepthPixelFormat::Depth32FloatStencil8))),
        _ => None,
    }
}

fn place(word: u64) -> String {
    format!("+{word:#x}")
}

fn a_pass(place: u64, colour: TextureHandle, kept: bool) -> Work {
    let part = |texture| TexturePart {
        texture,
        mip_level: 1,
        layer: 0,
    };
    let targets = PassTargets {
        colours: vec![Some(ColourTarget {
            part: part(colour),
            at_start: if kept { AtStart::Kept } else { AtStart::Cleared([0.0; 4]) },
            at_end: AtEnd::Stored,
        })],
        depth: Some(DepthTarget {
            part: part(DEPTH),
            depth_at_start: AtStart::Cleared(1.0),
            depth_at_end: AtEnd::Discarded,
            stencil: None,
        }),
        array_length: 0,
    };
    Work::Pass(PassListRecorder::new(&targets).finish().from_the_place(place))
}

/// Two texels by one of four floats of sixteen bits: the level 1 of the colour texture.
fn texels(red_of_the_first: u16) -> Vec<u8> {
    let halves = [red_of_the_first, 0x3c00, 0, 0x3c00, 0x4000, 0x7e00, 0, 0x3c00];
    halves.iter().flat_map(|half| half.to_le_bytes()).collect()
}

fn watching(frames: u32) -> Pictures {
    let mut pictures = Pictures::default();
    pictures.is_asked(wanted_of(&format!("watch {frames} +0x10")));
    pictures.a_frame_begins(1, false, 0);
    pictures
}

#[test]
fn a_request_is_one_of_two_lines() {
    assert_eq!(wanted_of("every target\n"), Some(Wanted::EveryTarget { least_draws: 0 }));
    assert_eq!(
        wanted_of("every target after 1000 draws"),
        Some(Wanted::EveryTarget { least_draws: 1001 })
    );
    assert_eq!(
        wanted_of("watch 300 +0x10 +0x20"),
        Some(Wanted::Watched {
            frames: 300,
            places: vec!["+0x10".to_string(), "+0x20".to_string()]
        })
    );
    for not_one in [
        "",
        "every",
        "every target after many draws",
        "every target soon",
        "watch 3",
        "watch 0 +0x10",
        "watch many +0x10",
        "all of it",
    ] {
        assert_eq!(wanted_of(not_one), None, "{not_one}");
    }
}

#[test]
fn a_level_is_copied_whole_in_the_size_it_has_and_a_plane_of_a_volume_by_its_depth() {
    let pass = a_pass(0x10, COLOUR, false);
    let Work::Pass(list) = &pass else { unreachable!() };
    let targets = targets_of(&read_pass_list(list.words(), 0).unwrap().targets);
    let copy = copy_of(3, 0x10, &targets[0], When::BehindThePiece, seen(COLOUR)).unwrap();
    assert_eq!((copy.width, copy.height, copy.slice, copy.plane), (2, 1, 0, 0));
    assert_eq!((copy.row_byte_count(), copy.byte_count()), (16, 16));
    let mut in_a_volume = targets[0].clone();
    in_a_volume.part.layer = 5;
    let volume = SeenByAHandle {
        texture_type: ViewTextureType::Volume,
        ..seen(COLOUR).unwrap()
    };
    let copy = copy_of(3, 0x10, &in_a_volume, When::BehindThePiece, Some(volume)).unwrap();
    assert_eq!((copy.slice, copy.plane), (0, 5));
}

#[test]
fn what_is_not_copied_has_its_reason() {
    let pass = a_pass(0x10, COLOUR, false);
    let Work::Pass(list) = &pass else { unreachable!() };
    let targets = targets_of(&read_pass_list(list.words(), 0).unwrap().targets);
    let of = |target: &Target, seen| copy_of(0, 0, target, When::BehindThePiece, seen).unwrap_err();
    assert_eq!(of(&targets[1], seen(DEPTH)), NotCopied::DiscardedByThePass);
    assert_eq!(of(&targets[0], None), NotCopied::NotInTheBookOfTargetTextures);
    let of_samples = SeenByAHandle {
        sample_count: 4,
        ..seen(COLOUR).unwrap()
    };
    assert_eq!(of(&targets[0], Some(of_samples)), NotCopied::ATextureOfSamples);
    let packed = SeenByAHandle {
        pixel_format: TargetPixelFormat::Colour(ColourPixelFormat::Abgr4Unorm),
        ..seen(COLOUR).unwrap()
    };
    assert_eq!(of(&targets[0], Some(packed)), NotCopied::APackedFormatOfSixteenBits);
    let large = SeenByAHandle {
        width: 16384,
        height: 16384,
        ..seen(COLOUR).unwrap()
    };
    assert_eq!(of(&targets[0], Some(large)), NotCopied::MoreBytesThanACopyBrings);
    let mut stencil = targets[0].clone();
    stencil.name = "stencil".to_string();
    assert_eq!(of(&stencil, seen(COLOUR)), NotCopied::TheStencilPlane);
    // In front of the piece what the pass discards at its end is still what it begins with.
    assert!(copy_of(0, 0, &targets[1], When::InFrontOfThePiece, seen(DEPTH)).is_ok());
}

#[test]
fn nothing_is_copied_while_nothing_is_asked() {
    let mut pictures = Pictures::default();
    pictures.a_frame_begins(1, true, 0);
    assert!(!pictures.is_on());
    let (around, lines) = pictures.of_these(&[a_pass(0x10, COLOUR, true)], Some(0), &place, &seen);
    assert!(around.is_empty() && lines.is_empty());
}

#[test]
fn every_target_waits_for_the_books_whole_frame_and_lasts_that_frame() {
    let mut pictures = Pictures::default();
    pictures.is_asked(wanted_of("every target after 1000 draws"));
    assert!(!pictures.every_target_is_asked(1000) && pictures.every_target_is_asked(1001) && !pictures.is_on());
    pictures.a_frame_begins(6, true, 1000);
    assert!(pictures.is_asked_or_on() && !pictures.is_on(), "a frame of too few draws was shown");
    pictures.a_frame_begins(7, false, 1001);
    assert!(pictures.is_asked_or_on() && !pictures.is_on(), "the book writes no frame yet");
    pictures.a_frame_begins(8, true, 1001);
    assert!(pictures.is_on() && !pictures.every_target_is_asked(1001));
    let works = [a_pass(0x10, COLOUR, true), a_pass(0x20, COLOUR, false)];
    let (around, lines) = pictures.of_these(&works, Some(5), &place, &seen);
    // Behind each pass its colour; nothing in front; the depth is discarded and said so.
    assert_eq!(
        around
            .iter()
            .map(|around| (around.in_front.len(), around.behind.len()))
            .collect::<Vec<_>>(),
        [(0, 1), (0, 1)]
    );
    assert_eq!(around[1].behind[0].piece, 6);
    assert_eq!(
        lines[0],
        Line::OfAPieceOfTheWholeFrame {
            piece: 5,
            text: "depth: not copied: the pass discards it".to_string()
        }
    );
    let said = pictures.copied(&around[1].behind[0], &texels(0x3c00), &place);
    let name = "0006_+0x20_colour0_level1_layer0_metal115.exr";
    assert_eq!(said.file.as_ref().map(|(name, _)| name.as_str()), Some(name));
    assert_eq!(
        said.line,
        Some(Line::OfAPieceOfTheWholeFrame {
            piece: 6,
            text: format!(
                "colour 0: 2 x 1 of level 1 layer 0, Metal's format 115: R least 1 middle 2 greatest 2; \
                 G least 1 middle 1 greatest 1, NOT NUMBERS 1; B least 0 middle 0 greatest 0; \
                 A least 1 middle 1 greatest 1, file {name}"
            )
        })
    );
    pictures.a_frame_begins(9, false, 5000);
    assert!(!pictures.is_asked_or_on());
    assert_eq!(pictures.take_the_frame_with_pictures(), Some(8));
    assert_eq!(
        pictures.take_the_frame_with_pictures(),
        None,
        "the book of that frame is written once"
    );
}

#[test]
fn a_watched_place_is_copied_for_its_frames_and_a_kept_target_in_front_too() {
    let mut pictures = watching(2);
    let works = [a_pass(0x30, COLOUR, true), a_pass(0x10, COLOUR, true)];
    let (around, _) = pictures.of_these(&works, None, &place, &seen);
    assert_eq!(
        (around[0].in_front.len(), around[0].behind.len()),
        (0, 0),
        "not a place that is watched"
    );
    assert_eq!((around[1].in_front.len(), around[1].behind.len()), (1, 1));
    assert_eq!(around[1].behind[0].piece, 1);
    assert_eq!(pictures.copied(&around[1].in_front[0], &texels(0), &place), Said::default());
    let said = pictures.copied(&around[1].behind[0], &texels(0x3c00), &place);
    assert_eq!(said.file, None, "lines only");
    let Some(Line::Watched(line)) = said.line else {
        panic!("a line of what is watched")
    };
    assert!(line.starts_with("frame 1 piece 1 from +0x10: colour 0: 2 x 1"), "{line}");
    assert!(line.ends_with("; at its start: not seen before"), "{line}");

    // The frame after: first as it was left, then written by another meanwhile.
    pictures.a_frame_begins(2, false, 0);
    let (around, _) = pictures.of_these(&works[1..], None, &place, &seen);
    pictures.copied(&around[0].in_front[0], &texels(0x3c00), &place);
    let Some(Line::Watched(line)) = pictures.copied(&around[0].behind[0], &texels(0x4000), &place).line else {
        panic!("a line")
    };
    assert!(line.ends_with("; at its start as frame 1 piece 1 left it"), "{line}");
    let (around, _) = pictures.of_these(&works[1..], None, &place, &seen);
    pictures.copied(&around[0].in_front[0], &texels(0), &place);
    let Some(Line::Watched(line)) = pictures.copied(&around[0].behind[0], &texels(0), &place).line else {
        panic!("a line")
    };
    assert!(line.ends_with("; AT ITS START NOT AS FRAME 2 PIECE 0 LEFT IT"), "{line}");

    pictures.a_frame_begins(3, false, 0);
    assert!(!pictures.is_on(), "two frames were asked for");
}

#[test]
fn a_watched_frame_has_a_most_of_copies_and_a_second_request_waits_for_none() {
    let mut pictures = watching(1);
    let works: Vec<Work> = (0..MOST_COPIES_OF_A_WATCHED_FRAME + 2)
        .map(|_| a_pass(0x10, COLOUR, false))
        .collect();
    let (around, _) = pictures.of_these(&works, None, &place, &seen);
    let copies: usize = around.iter().map(|around| around.behind.len()).sum();
    assert_eq!(copies, MOST_COPIES_OF_A_WATCHED_FRAME);
    pictures.is_asked(wanted_of("every target"));
    assert!(!pictures.every_target_is_asked(0));
    let rows: Vec<_> = pictures.rows().collect();
    assert!(rows.contains(&("REQUESTS LEFT OUT: one was running", 1)));
    assert!(rows.contains(&("NOT COPIED: more copies than a watched frame has", 2)));
}

#[test]
fn frames_in_a_row_have_a_line_for_every_piece_and_small_pictures() {
    assert_eq!(
        wanted_of("every target of 8 frames after 1000 draws"),
        Some(Wanted::FramesInARow {
            frames: 8,
            least_draws: 1001
        })
    );
    assert_eq!(wanted_of("every target of 0 frames"), None);
    let mut pictures = Pictures::default();
    pictures.is_asked(wanted_of("every target of 2 frames after 10 draws"));
    pictures.a_frame_begins(4, false, 10);
    assert!(!pictures.is_on() && pictures.is_asked_or_on(), "a frame of too few draws");
    pictures.a_frame_begins(5, false, 11);
    let compute = Work::Compute(graphics_layer_metal::list::ListRecorder::new().finish());
    let (around, lines) = pictures.of_these(&[compute, a_pass(0x10, COLOUR, true)], None, &place, &seen);
    assert_eq!((around[1].in_front.len(), around[1].behind.len()), (0, 1));
    let of_frame_5 = |text: &str| Line::OfAFrame {
        frame: 5,
        text: text.to_string(),
    };
    assert_eq!(
        lines,
        [
            of_frame_5("piece 0000 from +0x0: compute"),
            of_frame_5("piece 0001 from +0x10: render pass"),
            of_frame_5("piece 0001 from +0x10: depth: not copied: the pass discards it"),
        ]
    );
    let said = pictures.copied(&around[1].behind[0], &texels(0x3c00), &place);
    assert!(matches!(&said.line, Some(Line::OfAFrame { frame: 5, text }) if text.starts_with("piece 0001 from +0x10: colour 0: 2 x 1")));
    assert!(said.file.is_some());
    pictures.a_frame_begins(6, false, 0);
    assert!(pictures.is_on(), "the second frame, whatever the first drew");
    pictures.a_frame_begins(7, false, 5000);
    assert!(!pictures.is_asked_or_on());
}

#[test]
fn a_small_picture_is_every_nth_texel_of_every_nth_row() {
    // 700 wide: every third texel, 234 wide; 4 rows: the first and the fourth.
    let values: Vec<f32> = (0..700 * 4).map(|number| number as f32).collect();
    let (width, height, small) = every_nth_texel(700, 4, 1, &values);
    assert_eq!((width, height, small.len()), (234, 2, 468));
    assert_eq!((small[0], small[1], small[234]), (0.0, 3.0, 2100.0));
    let (width, height, same) = every_nth_texel(320, 2, 2, &values[..1280]);
    assert_eq!((width, height, same.len()), (320, 2, 1280));
}

#[test]
fn what_the_dispatches_of_a_run_write_is_copied_behind_it_and_a_volume_with_all_its_planes() {
    const VOLUME: TextureHandle = TextureHandle(0x72);
    let seen_with_a_volume = |handle| match handle {
        VOLUME => Some(SeenByAHandle {
            texture_type: ViewTextureType::Volume,
            depth: 3,
            ..seen(COLOUR).unwrap()
        }),
        other => seen(other),
    };
    let run = graphics_layer_metal::list::ListRecorder::new().finish();
    let run = run
        .from_the_place(0x40)
        .with_the_textures_its_programs_write(vec![(0x40, COLOUR), (0x50, VOLUME), (0x50, TextureHandle(1))]);
    let mut pictures = Pictures::default();
    pictures.is_asked(wanted_of("every target of 1 frames"));
    pictures.a_frame_begins(2, false, 0);
    let (around, lines) = pictures.of_these(&[Work::Compute(run.clone())], None, &place, &seen_with_a_volume);
    let behind = &around[0].behind;
    assert_eq!(behind.len(), 2);
    assert_eq!(
        (behind[0].place, behind[0].name.as_str(), behind[0].plane_count),
        (0x40, "written 0", 1)
    );
    assert_eq!(
        (behind[1].place, behind[1].plane_count, behind[1].byte_count()),
        (0x50, 3, 4 * 2 * 8 * 3)
    );
    assert_eq!(
        lines[1],
        Line::OfAFrame {
            frame: 2,
            text: "piece 0000 from +0x50: written 2: NOT COPIED: not in the book of target textures".to_string()
        }
    );
    let bytes = vec![0u8; behind[1].byte_count() as usize];
    let said = pictures.copied(&behind[1], &bytes, &place);
    assert!(matches!(&said.line, Some(Line::OfAFrame { text, .. }) if text.contains("written 1: 4 x 2 x 3 planes of level 0")));

    // Watched by the place of the dispatch: in front as well, since a dispatch keeps what it does not write.
    let mut pictures = Pictures::default();
    pictures.is_asked(wanted_of("watch 1 +0x50"));
    pictures.a_frame_begins(1, false, 0);
    let (around, _) = pictures.of_these(&[Work::Compute(run)], None, &place, &seen_with_a_volume);
    assert_eq!((around[0].in_front.len(), around[0].behind.len()), (1, 1));
    assert_eq!(around[0].in_front[0].part.texture, VOLUME);
}

#[test]
fn once_stopped_nothing_is_copied() {
    let mut pictures = watching(5);
    pictures.stop("STOPPED: NO MEMORY FOR A COPY");
    assert!(!pictures.is_on());
    assert!(pictures.of_these(&[a_pass(0x10, COLOUR, false)], None, &place, &seen).0.is_empty());
}

#[test]
fn the_files_lie_beside_the_book() {
    let book = Path::new("/somewhere/run.book");
    assert_eq!(file_of_a_request(book), Path::new("/somewhere/run.book.wanted"));
    assert_eq!(book_of_a_frame_with_pictures(book, 812), Path::new("/somewhere/run.book.frame812"));
    assert_eq!(folder_of_pictures(book, 812), Path::new("/somewhere/run.book.frame812.pictures"));
    assert_eq!(file_of_what_is_watched(book), Path::new("/somewhere/run.book.watched"));
}
