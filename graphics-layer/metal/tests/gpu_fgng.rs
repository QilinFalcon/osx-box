//! The frame between by ps5-fgng's passes (`encodeFgngBefore`, `fgng-ps5/`), held against the frames the same planes
//! gave before: the net under any rewrite of the passes or of how the layer runs them. Every case goes through the
//! two calls the game's frame makes (`native/test_host_fgng.h`), so nothing here knows a pass, a buffer or a table.
//!
//! The cases (`tests/fgng_cases/mod.rs`) are scenes made from numbers alone (cameras that pan, drive and roll;
//! things that cross, a followed car with its shadow, thin things, a swarm; the marks and places of the game's
//! interface; motion that is no number; odd sizes; breaks in the history) and the bursts of the game's own frames at
//! its own sizes, where a dump of the layer's lies under `local/` (they are left out, and said so, where it does not).
//!
//! What is kept from before: a line a frame in `tests/fgng_cases/golden.txt` (whether a frame was made, its size, a
//! sum over its bytes), in the repository; and the frames themselves as bytes under
//! `local/tools/work/fgng/golden/`, which are not. A frame whose sum differs is held against the kept bytes, and the
//! test says how many bytes differ and by how much, where, and writes both frames and their difference as pictures
//! into `local/tools/work/fgng/differs/`.
//!
//!   cargo test --offline --features gpu-tests --test gpu_fgng -- --nocapture
//!
//! Asked for by the environment:
//!   FGNG_GOLDEN=write          keeps the frames made now as the ones to hold later runs against. Only with the passes
//!                              that are known to be right.
//!   FGNG_ONLY=<part of a name> only the cases whose name has it.
//!   FGNG_REPEAT=<n>            every case n times, each run held against the first: do the same planes give the same
//!                              frame at all?
//!   FGNG_MOST_DIFFERENCE=<d> FGNG_MOST_BYTES_IN_A_MILLION=<n>
//!                              a frame passes when no byte differs by more than d and at most n of a million bytes
//!                              differ at all (both 0 without them: the same bytes). Needs the kept bytes.
//!   FGNG_PICTURES=1            every case's game frames and made frames as pictures, into
//!                              `local/tools/work/fgng/pictures/` (the frame in a row: <frame>-game, <frame>-made, ...).
//!   GRAPHICS_LAYER_FGNG_ROOT=<folder>  the passes from another folder than fgng-ps5/metal.
//!   FGNG_LOCAL=<folder>        another folder than the repository's `local`.
//!   FGNG_TIMING_ROUNDS=<n>     what a made frame costs the GPU: after each case, n more frames of its last planes one
//!                              behind the other on a warm GPU, the mean of the best of three such rows on stderr
//!                              (`fgng timing WxH: ms`). The time printed with each case is of single frames between
//!                              the test's own copies, and says less. `local/tools/work/fgng/time.sh` runs it over the
//!                              game's bursts; `GRAPHICS_LAYER_FGNG_PARTS=<n>` times the first parts alone.
//!
//! One process, one test; a case after the other, every command buffer waited for; one the GPU does not finish in
//! `STEP_TIMEOUT_MILLISECONDS` ends the process (status 70). The largest case holds five frames of 2560 x 1440.
#![cfg(all(feature = "gpu-tests", target_os = "macos"))]

mod fgng_cases;

use fgng_cases::{Case, Frame};
// The native side is linked with the crate.
use graphics_layer_metal as _;
use std::collections::BTreeMap;
use std::ffi::{CString, c_char};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const STEP_TIMEOUT_MILLISECONDS: u32 = 4_000;
const CASE_TIMEOUT_MILLISECONDS: u32 = 40_000;

/// As `SeamsFgngTestFrame`.
#[repr(C)]
struct NativeFrame {
    picture: *const u8,
    depth: *const f32,
    motion: *const u16,
    made: *mut u8,
    gpu_milliseconds: f64,
    render_width: u32,
    render_height: u32,
    display_width: u32,
    display_height: u32,
    motion_scale_x: f32,
    motion_scale_y: f32,
    depth_is_plain: u8,
    history_is_dropped: u8,
    nothing_is_kept: u8,
    back_buffer: u8,
    was_made: u32,
}

/// As `SeamsFgngTestAnswers`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Answers {
    stopped: u32,
    steps_sent_to_the_gpu: u32,
    results: [u64; 7],
}

const STOPPED_NAMES: [&str; 6] = [
    "ran to its end",
    "the process has no valid code signature; nothing was sent to the GPU",
    "no Metal 4 device",
    "something was not made (the maker of frames between, a buffer or a texture)",
    "the GPU reported an error",
    "out of time",
];
/// The words of the results that say the frame came from somewhere else than these passes, or from nowhere.
const INTERPOLATORS_MADE: usize = 1;
const NO_INTERPOLATOR: usize = 4;
const NO_TEXTURE: usize = 6;

unsafe extern "C" {
    fn graphics_layer_fgng_test_run(frames: *mut NativeFrame, frame_count: u32, root: *const c_char, step_timeout_milliseconds: u32, whole_timeout_milliseconds: u32) -> Answers;
}

/// What a run of a case gave: for each frame the made frame or nothing, and the GPU's milliseconds for it.
struct Ran {
    made: Vec<Option<Vec<u8>>>,
    milliseconds: Vec<f64>,
}

fn run(case: &Case, root: &CString) -> Result<Ran, String> {
    let mut made: Vec<Vec<u8>> = case.frames.iter().map(|frame| vec![0u8; (frame.display.0 * frame.display.1 * 4) as usize]).collect();
    let mut native: Vec<NativeFrame> = case
        .frames
        .iter()
        .zip(&mut made)
        .map(|(frame, made)| {
            assert_eq!(frame.picture.len(), made.len(), "{}: the picture's bytes", case.name);
            assert_eq!(frame.depth.len(), (frame.render.0 * frame.render.1) as usize, "{}: the depth's texels", case.name);
            assert_eq!(frame.motion.len(), frame.depth.len() * 2, "{}: the motion's halves", case.name);
            NativeFrame {
                picture: frame.picture.as_ptr(),
                depth: frame.depth.as_ptr(),
                motion: frame.motion.as_ptr(),
                made: made.as_mut_ptr(),
                gpu_milliseconds: 0.0,
                render_width: frame.render.0,
                render_height: frame.render.1,
                display_width: frame.display.0,
                display_height: frame.display.1,
                motion_scale_x: frame.motion_scale.0,
                motion_scale_y: frame.motion_scale.1,
                depth_is_plain: u8::from(frame.depth_is_plain),
                history_is_dropped: u8::from(frame.history_is_dropped),
                nothing_is_kept: u8::from(frame.nothing_is_kept),
                back_buffer: frame.back_buffer,
                was_made: 0,
            }
        })
        .collect();
    // SAFETY: every pointer is to a vector of this function or of the case, of the length the sizes beside it say
    // (asserted above), and all of them outlive the call; the native side keeps none.
    let answers = unsafe { graphics_layer_fgng_test_run(native.as_mut_ptr(), native.len() as u32, root.as_ptr(), STEP_TIMEOUT_MILLISECONDS, CASE_TIMEOUT_MILLISECONDS) };
    if answers.stopped != 0 {
        return Err(format!("stopped: {}", STOPPED_NAMES.get(answers.stopped as usize).copied().unwrap_or("?")));
    }
    if answers.results[INTERPOLATORS_MADE] != 0 || answers.results[NO_INTERPOLATOR] != 0 || answers.results[NO_TEXTURE] != 0 {
        return Err(format!("the frames were not made by these passes (are they all built?): results {:?}", answers.results));
    }
    let was_made: Vec<bool> = native.iter().map(|frame| frame.was_made != 0).collect();
    let milliseconds = native.iter().map(|frame| frame.gpu_milliseconds).collect();
    drop(native);
    Ok(Ran { made: made.into_iter().zip(was_made).map(|(bytes, was_made)| was_made.then_some(bytes)).collect(), milliseconds })
}

/// A sum over the bytes that any changed byte changes.
fn sum_of(bytes: &[u8]) -> u64 {
    let mut sum = 0xcbf2_9ce4_8422_2325u64 ^ bytes.len() as u64;
    let mut words = bytes.chunks_exact(8);
    for word in &mut words {
        sum = (sum ^ u64::from_le_bytes(word.try_into().expect("eight bytes"))).wrapping_mul(0x0000_0100_0000_01b3).rotate_left(29);
    }
    for byte in words.remainder() {
        sum = (sum ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    sum ^ (sum >> 32)
}

fn line_of(frame: &Frame, made: Option<&Vec<u8>>) -> String {
    made.map_or("none".to_string(), |bytes| format!("{}x{} {:016x}", frame.display.0, frame.display.1, sum_of(bytes)))
}

/// How a frame differs from the kept one.
struct Difference {
    bytes: u64,
    by_more_than_1: u64,
    by_more_than_16: u64,
    most: u8,
    pixels: u64,
    /// The pixel that differs most, and the box around all that differ: left, top, right, bottom.
    worst: (u32, u32),
    around: (u32, u32, u32, u32),
}

fn difference(made: &[u8], kept: &[u8], width: u32) -> Difference {
    let mut d = Difference { bytes: 0, by_more_than_1: 0, by_more_than_16: 0, most: 0, pixels: 0, worst: (0, 0), around: (u32::MAX, u32::MAX, 0, 0) };
    for (at, (one, other)) in made.chunks_exact(4).zip(kept.chunks_exact(4)).enumerate() {
        if one == other {
            continue;
        }
        let (x, y) = (at as u32 % width, at as u32 / width);
        d.pixels += 1;
        d.around = (d.around.0.min(x), d.around.1.min(y), d.around.2.max(x), d.around.3.max(y));
        for (a, b) in one.iter().zip(other) {
            let by = a.abs_diff(*b);
            d.bytes += u64::from(by > 0);
            d.by_more_than_1 += u64::from(by > 1);
            d.by_more_than_16 += u64::from(by > 16);
            if by > d.most {
                (d.most, d.worst) = (by, (x, y));
            }
        }
    }
    d
}

/// A picture file any viewer opens, from RGBA bytes with rows from the top.
fn write_picture(path: &Path, rgba: &[u8], width: u32, height: u32) {
    let row = (width as usize * 3).div_ceil(4) * 4;
    let mut file = Vec::with_capacity(54 + row * height as usize);
    file.extend(b"BM");
    file.extend((54 + row as u32 * height).to_le_bytes());
    file.extend([0u8; 4]);
    file.extend(54u32.to_le_bytes());
    file.extend(40u32.to_le_bytes());
    file.extend(width.to_le_bytes());
    file.extend(height.to_le_bytes());
    file.extend([1, 0, 24, 0]);
    file.extend([0u8; 24]);
    for y in (0..height as usize).rev() {
        let from = y * width as usize * 4;
        for pixel in rgba[from..from + width as usize * 4].chunks_exact(4) {
            file.extend([pixel[2], pixel[1], pixel[0]]);
        }
        file.resize(54 + row * (height as usize - y), 0);
    }
    let _ = std::fs::write(path, file);
}

fn number_asked(name: &str) -> u64 {
    std::env::var(name).ok().and_then(|said| said.parse().ok()).unwrap_or(0)
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    if values.is_empty() { 0.0 } else { values[values.len() / 2] }
}

/// The places of a pass's source where one small change makes another pass: (from, to, what stands there instead).
/// A number with a point becomes a quarter more (0 becomes 0.25); in the last pass alone, which writes nothing but
/// its picture, a comparison is turned round and an "and" becomes an "or" or the other way. No line of a loop's head
/// is touched, and no whole number: every loop still ends where it ended.
fn places_to_change(source: &str, with_the_tests: bool) -> Vec<(usize, usize, String)> {
    let mut places = Vec::new();
    let mut from = 0;
    for line in source.split_inclusive('\n') {
        let start = from;
        from += line.len();
        let trimmed = line.trim_start();
        if line.contains("for (") || trimmed.starts_with("//") || trimmed.starts_with('#') || !line.starts_with("    ") {
            continue;
        }
        let bytes = line.as_bytes();
        let mut at = 0;
        while at < bytes.len() {
            let begins = bytes[at].is_ascii_digit() && (at == 0 || !(bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_' || bytes[at - 1] == b'.'));
            if !begins {
                at += 1;
                continue;
            }
            let mut end = at;
            while end < bytes.len() && (bytes[end].is_ascii_digit() || bytes[end] == b'.') {
                end += 1;
            }
            let follows = bytes.get(end).copied().unwrap_or(b' ');
            // (a number from 100000 on stands for "none" or "endless": a quarter more of it is the same pass)
            if let (true, false, Ok(value)) = (line[at..end].contains('.'), follows.is_ascii_alphanumeric() || follows == b'_', line[at..end].parse::<f64>())
                && value < 100_000.0
            {
                places.push((start + at, start + end, format!("{:?}", if value == 0.0 { 0.25 } else { value * 1.25 })));
            }
            at = end.max(at + 1);
        }
        if with_the_tests {
            for (one, other) in [(" < ", " >= "), (" >= ", " < "), (" > ", " <= "), (" <= ", " > "), (" && ", " || "), (" || ", " && ")] {
                places.extend(line.match_indices(one).map(|(at, _)| (start + at, start + at + one.len(), other.to_string())));
            }
        }
    }
    places
}

/// `FGNG_MUTANTS=<n>`: how much of the passes do the cases watch? n times one small change is made to one pass (a
/// copy of the passes under `local/tools/work/fgng/mutants/`, which pass and which place by the mutant's number, from
/// `FGNG_FIRST_MUTANT` on), and the made scenes are run until a frame is not the kept one. A change no case sees is
/// printed with its line: a rule that is off in this build, or a hole in the cases.
fn hold_the_mutants(count: u64, first: u64, passes: &Path, folder: &Path, local: &Path, kept: &BTreeMap<(String, usize), String>, wanted: &dyn Fn(&str) -> bool) {
    // (the snapshot with the scatter is the layer's own pass, in metal4_frames_between.m: not changed here)
    const PASSES: [&str; 4] = ["resolve", "up", "holes", "down"];
    let mut cases: Vec<Case> = fgng_cases::made_cases().into_iter().filter(|case| wanted(&case.name) && case.frames.len() < 12).collect();
    // Behind the made scenes, for the mutants none of them sees: a burst of each of the game's drives.
    let mut drives: Vec<String> = Vec::new();
    for (name, from, presents) in fgng_cases::bursts_of_the_game(local) {
        let drive = from.to_string_lossy().into_owned();
        if wanted(&name) && !drives.contains(&drive) {
            if let Some(case) = fgng_cases::case_of_a_burst(&name, &from, &presents) {
                cases.push(case);
                drives.push(drive);
            }
        }
    }
    let sources: Vec<String> = PASSES.iter().map(|pass| std::fs::read_to_string(passes.join(format!("{pass}.metal"))).expect("the pass is read")).collect();
    let places: Vec<Vec<(usize, usize, String)>> = sources.iter().enumerate().map(|(at, source)| places_to_change(source, at == 0)).collect();
    println!("places to change: {:?}", PASSES.iter().zip(&places).map(|(pass, places)| (pass, places.len())).collect::<Vec<_>>());
    let (mut seen, mut unseen, mut not_built) = (0u32, Vec::new(), 0u32);
    let mut seen_by: BTreeMap<String, u32> = BTreeMap::new();
    for mutant in first..first + count {
        // A place of all the passes' places, each as likely as any other, and no place twice in a row of mutants:
        // the mutant's number times a step that shares no factor with their count.
        let all: usize = places.iter().map(Vec::len).sum();
        let mut step = all / 2 + 1;
        while (1..=step).rev().any(|d| d > 1 && step % d == 0 && all % d == 0) {
            step += 1;
        }
        let mut place = (mutant as usize).wrapping_mul(step) % all;
        let pass = places.iter().position(|of_a_pass| {
            let here = place < of_a_pass.len();
            if !here {
                place -= of_a_pass.len();
            }
            here
        }).expect("a place of a pass");
        let (from, to, instead) = &places[pass][place];
        let source = &sources[pass];
        let line = source[..*from].matches('\n').count() + 1;
        let what = format!("{}.metal:{line}  \"{}\" for \"{}\" in: {}", PASSES[pass], instead.trim(), source[*from..*to].trim(), source.lines().nth(line - 1).unwrap_or("").trim());
        let root = folder.join(mutant.to_string());
        std::fs::create_dir_all(&root).expect("the mutant's folder is made");
        for name in PASSES {
            let text = if name == PASSES[pass] { format!("{}{instead}{}", &source[..*from], &source[*to..]) } else { std::fs::read_to_string(passes.join(format!("{name}.metal"))).expect("the pass is read") };
            std::fs::write(root.join(format!("{name}.metal")), text).expect("the mutant's pass is written");
        }
        let root_name = CString::new(root.to_str().expect("a path in UTF-8")).expect("a path without a zero");
        let mut by: Option<String> = None;
        let mut built = true;
        for case in &cases {
            let Ok(ran) = run(case, &root_name) else {
                built = false;
                break;
            };
            let differs = ran.made.iter().enumerate().any(|(frame, made)| kept.get(&(case.name.clone(), frame)).is_some_and(|before| *before != line_of(&case.frames[frame], made.as_ref())));
            if differs {
                by = Some(case.name.clone());
                break;
            }
        }
        let _ = std::fs::remove_dir_all(&root);
        match (built, by) {
            (false, _) => {
                not_built += 1;
                println!("mutant {mutant}: not built        {what}");
            }
            (true, Some(case)) => {
                seen += 1;
                *seen_by.entry(case.clone()).or_default() += 1;
                println!("mutant {mutant}: seen by {case}");
            }
            (true, None) => {
                println!("mutant {mutant}: SEEN BY NO CASE  {what}");
                unseen.push(what);
            }
        }
    }
    println!("{seen} of {} mutants that were built are seen by a case, {} by none; {not_built} were not built", seen + unseen.len() as u32, unseen.len());
    println!("the first case to see a mutant, and how many: {seen_by:?}");
}

#[test]
fn the_same_planes_give_the_frames_kept_from_before() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let passes = std::env::var_os("GRAPHICS_LAYER_FGNG_ROOT").map_or_else(|| manifest.join("fgng-ps5/metal"), PathBuf::from);
    let root = CString::new(passes.to_str().expect("a path in UTF-8")).expect("a path without a zero");
    let local = std::env::var_os("FGNG_LOCAL").map_or_else(|| manifest.join("../../local"), PathBuf::from);
    let kept_bytes = local.join("tools/work/fgng/golden");
    let differs = local.join("tools/work/fgng/differs");
    let kept_lines = manifest.join("tests/fgng_cases/golden.txt");
    let writes = std::env::var("FGNG_GOLDEN").is_ok_and(|said| said == "write");
    let only = std::env::var("FGNG_ONLY").ok();
    let repeats = number_asked("FGNG_REPEAT").max(1);
    let pictures = std::env::var_os("FGNG_PICTURES").map(|_| local.join("tools/work/fgng/pictures"));
    if let Some(folder) = &pictures {
        std::fs::create_dir_all(folder).expect("the folder of the pictures is made");
    }
    let (most_difference, most_bytes_in_a_million) = (number_asked("FGNG_MOST_DIFFERENCE"), number_asked("FGNG_MOST_BYTES_IN_A_MILLION"));

    // The lines kept: "<case> <frame> none" or "<case> <frame> <width>x<height> <sum>".
    let mut kept: BTreeMap<(String, usize), String> = BTreeMap::new();
    for line in std::fs::read_to_string(&kept_lines).unwrap_or_default().lines().filter(|line| !line.starts_with('#') && !line.trim().is_empty()) {
        let mut parts = line.splitn(3, ' ');
        if let (Some(name), Some(Ok(frame)), Some(rest)) = (parts.next(), parts.next().map(str::parse), parts.next()) {
            kept.insert((name.to_string(), frame), rest.to_string());
        }
    }

    let wanted = |name: &str| only.as_deref().is_none_or(|part| name.contains(part));
    let mutants = number_asked("FGNG_MUTANTS");
    if mutants > 0 {
        return hold_the_mutants(mutants, number_asked("FGNG_FIRST_MUTANT"), &passes, &local.join("tools/work/fgng/mutants"), &local, &kept, &wanted);
    }
    let mut cases: Vec<Box<dyn FnOnce() -> Option<Case>>> = Vec::new();
    for case in fgng_cases::made_cases() {
        if wanted(&case.name) {
            cases.push(Box::new(move || Some(case)));
        }
    }
    let bursts = fgng_cases::bursts_of_the_game(&local);
    if bursts.is_empty() {
        println!("NO FRAMES OF THE GAME under {}: only the made scenes are run", local.display());
    }
    let names_of_the_game: Vec<String> = bursts.iter().map(|burst| burst.0.clone()).collect();
    for (name, folder, presents) in bursts {
        if wanted(&name) {
            cases.push(Box::new(move || {
                let case = fgng_cases::case_of_a_burst(&name, &folder, &presents);
                if case.is_none() {
                    println!("left out  {name}: a plane is missing, or the picture is not the 8-bit one");
                }
                case
            }));
        }
    }

    let mut failures = String::new();
    let (mut frames_made, mut frames_held, mut cases_run) = (0u32, 0u32, 0u32);
    let mut times_of_the_game: Vec<f64> = Vec::new();
    if writes {
        std::fs::create_dir_all(&kept_bytes).expect("the folder of the kept bytes is made");
    }
    for load in cases {
        let Some(case) = load() else { continue };
        let ran = match run(&case, &root) {
            Ok(ran) => ran,
            Err(why) => {
                println!("FAILED    {}: {why}", case.name);
                let _ = writeln!(failures, "{}: {why}", case.name);
                continue;
            }
        };
        cases_run += 1;
        for again in 1..repeats {
            let Ok(other) = run(&case, &root) else { continue };
            if case.is_of_the_game {
                times_of_the_game.extend(other.made.iter().zip(&other.milliseconds).filter(|(made, _)| made.is_some()).map(|(_, ms)| *ms));
            }
            for (frame, (one, two)) in ran.made.iter().zip(&other.made).enumerate() {
                let (Some(one), Some(two)) = (one, two) else { continue };
                let d = difference(two, one, case.frames[frame].display.0);
                if d.bytes > 0 {
                    println!("NOT THE SAME TWICE  {} frame {frame}, run {again}: {} bytes differ, the most by {}, at {:?}", case.name, d.bytes, d.most, d.worst);
                    let _ = writeln!(failures, "{} frame {frame}: the same planes gave another frame in run {again}", case.name);
                }
            }
        }
        let mut times: Vec<f64> = ran.made.iter().zip(&ran.milliseconds).filter(|(made, _)| made.is_some()).map(|(_, ms)| *ms).collect();
        if case.is_of_the_game {
            times_of_the_game.extend(&times);
        }
        if let Some(folder) = &pictures {
            for (frame, made) in ran.made.iter().enumerate() {
                let (width, height) = case.frames[frame].display;
                write_picture(&folder.join(format!("{}-{frame}-game.bmp", case.name)), &case.frames[frame].picture, width, height);
                if let Some(bytes) = made {
                    write_picture(&folder.join(format!("{}-{frame}-made.bmp", case.name)), bytes, width, height);
                }
            }
        }
        let mut said = String::new();
        for (frame, made) in ran.made.iter().enumerate() {
            let line = line_of(&case.frames[frame], made.as_ref());
            let key = (case.name.clone(), frame);
            let bytes_at = kept_bytes.join(format!("{}-{frame}.raw", case.name));
            frames_made += u32::from(made.is_some());
            if writes {
                kept.insert(key, line);
                match made {
                    Some(bytes) => std::fs::write(&bytes_at, bytes).unwrap_or_else(|error| panic!("{}: {error}", bytes_at.display())),
                    None => drop(std::fs::remove_file(&bytes_at)),
                }
                continue;
            }
            frames_held += 1;
            let Some(before) = kept.get(&key) else {
                let _ = write!(said, " frame {frame}: nothing kept from before (FGNG_GOLDEN=write keeps it);");
                continue;
            };
            if *before == line {
                continue;
            }
            let (Some(bytes), false) = (made, before == "none") else {
                let _ = write!(said, " frame {frame}: kept \"{before}\", now \"{line}\";");
                continue;
            };
            let (width, height) = case.frames[frame].display;
            let Some(kept_frame) = std::fs::read(&bytes_at).ok().filter(|read| read.len() == bytes.len() && before.ends_with(&format!("{:016x}", sum_of(read)))) else {
                let _ = write!(said, " frame {frame}: differs (sum {line}, kept {before}; the kept bytes are not at {}, so no more can be said);", bytes_at.display());
                continue;
            };
            let d = difference(bytes, &kept_frame, width);
            let in_a_million = d.bytes * 1_000_000 / bytes.len() as u64;
            let passes = u64::from(d.most) <= most_difference && in_a_million <= most_bytes_in_a_million;
            let told = format!(
                " frame {frame}: {} of {} bytes differ ({in_a_million} in a million; {} by more than 1, {} by more than 16; the most {} at pixel {:?}), {} pixels inside {:?}",
                d.bytes, bytes.len(), d.by_more_than_1, d.by_more_than_16, d.most, d.worst, d.pixels, d.around
            );
            if passes {
                println!("near      {}:{told}", case.name);
                continue;
            }
            let _ = std::fs::create_dir_all(&differs);
            let shown: Vec<u8> = bytes.chunks_exact(4).zip(kept_frame.chunks_exact(4)).flat_map(|(one, other)| {
                let by = one.iter().zip(other).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
                let dim = (u16::from(other[0]) + u16::from(other[1]) + u16::from(other[2])) as u8 / 12;
                if by == 0 { [dim, dim, dim, 255] } else { [255, 255 - by.saturating_mul(8).min(255), 0, 255] }
            }).collect();
            for (kind, picture) in [("now", bytes), ("kept", &kept_frame), ("where", &shown)] {
                write_picture(&differs.join(format!("{}-{frame}-{kind}.bmp", case.name)), picture, width, height);
            }
            let _ = write!(said, "{told}; pictures in {};", differs.display());
        }
        let cost = median(&mut times);
        if said.is_empty() {
            println!("{}  {} ({} frames, {} made, {cost:.2} ms of GPU a made frame)", if writes { "kept    " } else { "the same" }, case.name, ran.made.len(), times.len());
        } else {
            println!("DIFFERS   {}:{said}", case.name);
            let _ = writeln!(failures, "{}:{said}", case.name);
        }
    }

    if writes {
        let mut text = String::from(
            "# The frames ps5-fgng's passes made of the cases of tests/gpu_fgng.rs when they were known to be right:\n# <case> <frame> none | <case> <frame> <width>x<height> <sum over the bytes>. Written by FGNG_GOLDEN=write.\n",
        );
        for ((name, frame), rest) in &kept {
            let _ = writeln!(text, "{name} {frame} {rest}");
        }
        std::fs::write(&kept_lines, text).expect("the lines are written");
        println!("kept: {frames_made} made frames of {cases_run} cases; lines in {}, bytes in {}", kept_lines.display(), kept_bytes.display());
    } else {
        // A case whose frames are kept and that was not run: said, so that a run without the game's frames is not
        // taken for a whole one.
        let run_names: Vec<&String> = kept.keys().map(|key| &key.0).collect();
        let missing: Vec<&String> = run_names.into_iter().filter(|name| name.starts_with("game-") && !names_of_the_game.contains(name) && wanted(name)).collect();
        if let Some(first) = missing.first() {
            println!("NOT RUN: {} kept frames of the game have no dump here (the first: {first})", missing.len());
        }
        println!("{frames_held} frames of {cases_run} cases held against the kept ones, {frames_made} of them made frames");
    }
    if !times_of_the_game.is_empty() {
        let count = times_of_the_game.len();
        let least = times_of_the_game.iter().copied().fold(f64::INFINITY, f64::min);
        println!("the game's own frames: {:.2} ms of GPU a made frame in the middle, {least:.2} at the least, over {count} frames (whatever else the GPU ran beside counts in)", median(&mut times_of_the_game));
    }
    assert!(failures.is_empty(), "frames differ from the kept ones:\n{failures}");
    assert!(cases_run > 0, "no case was run");
}
