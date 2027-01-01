//! What the launcher tells the host, in the environment of the process; the launcher has read
//! and checked it. The one place that knows these names.
use std::num::NonZeroUsize;
use std::path::PathBuf;

fn is_on(name: &str) -> bool {
    std::env::var(name).is_ok_and(|value| value == "1")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

/// `2560x1440`.
fn size(name: &str) -> Option<Size> {
    let text = std::env::var(name).ok()?;
    let (width, height) = text.split_once('x')?;
    Some(Size { width: width.parse().ok()?, height: height.parse().ok()? })
}

/// The size the game puts out.
pub fn shown_size() -> Option<Size> {
    size("HOST_SHOWN_SIZE")
}

/// The size the game draws for the layer's upscaler; none where it uses its own.
pub fn drawn_size() -> Option<Size> {
    size("HOST_DRAWN_SIZE")
}

/// How many of the people, or cars, the game wants are there: 1 for all.
fn share(name: &str) -> f32 {
    std::env::var(name).ok().and_then(|text| text.parse().ok()).unwrap_or(1.0)
}

pub fn people() -> f32 {
    share("HOST_PEOPLE")
}

pub fn cars() -> f32 {
    share("HOST_CARS")
}

/// How far the world's detail is drawn, as a part of the game's own distance: 1 leaves the game's.
pub fn draw_distance() -> f32 {
    share("HOST_DRAW_DISTANCE")
}

/// The anisotropy the ground's textures are read with at least: 1 is the game's own.
pub fn least_anisotropy() -> u8 {
    std::env::var("HOST_LEAST_ANISOTROPY").ok().and_then(|text| text.parse().ok()).unwrap_or(1)
}

/// For what the host writes for itself.
pub fn own_folder() -> Option<PathBuf> {
    std::env::var_os("HOST_OWN_FOLDER").map(PathBuf::from)
}

/// For what the game keeps on this machine besides its saves.
pub fn local_folder() -> Option<String> {
    std::env::var("HOST_LOCAL_FOLDER").ok()
}

/// The text of the player's `controls.toml`, where there is one.
pub fn controls() -> std::io::Result<Option<String>> {
    std::env::var_os("HOST_CONTROLS").map(std::fs::read_to_string).transpose()
}

/// For the user's saves.
pub fn saves_folder() -> Option<PathBuf> {
    std::env::var_os("HOST_SAVES_FOLDER").map(PathBuf::from)
}

/// The folder of the host before this one, whose saves are copied into an empty folder.
pub fn saves_to_copy() -> Option<PathBuf> {
    std::env::var_os("HOST_SAVES_FROM").map(PathBuf::from)
}

/// The folder of the light packs, which hold what the game's own files have given back.
pub fn light_packs() -> Option<PathBuf> {
    std::env::var_os("HOST_LIGHT_PACKS").map(PathBuf::from)
}

/// The folder of the trainer menu.
pub fn trainer() -> Option<PathBuf> {
    std::env::var_os("HOST_TRAINER").map(PathBuf::from)
}

/// The model Lucia is made with, by the hash of its name; none for her own.
pub fn lucia_as() -> Option<u64> {
    u64::from_str_radix(&std::env::var("HOST_LUCIA_AS").ok()?, 16).ok()
}

/// How many programs are converted at once, each in a process of its own.
pub fn converters() -> NonZeroUsize {
    std::env::var("HOST_CONVERTERS").ok().and_then(|count| count.parse().ok()).unwrap_or(NonZeroUsize::MIN)
}

/// The game's ray tracing is wanted: also by a launcher that does not say so.
pub fn rays() -> bool {
    std::env::var("HOST_RAYS").map_or(true, |value| value != "0")
}

/// The game is to take itself for the Series S, with that console's sizes of memory.
pub fn smaller_console() -> bool {
    std::env::var("HOST_CONSOLE").is_ok_and(|value| value == "s")
}

/// Also the pipelines no run has drawn with are built before the player plays.
pub fn everything_ahead() -> bool {
    std::env::var("HOST_EVERYTHING_AHEAD").map_or(true, |value| value != "0")
}

pub fn frames_between() -> bool {
    is_on("HOST_FRAMES_BETWEEN")
}

/// Light above the desktop's white is wanted.
pub fn hdr() -> bool {
    is_on("HOST_HDR")
}

/// The player's `settings.toml`, where the launcher named it: the menu writes there what holds from the next start.
pub fn file() -> Option<PathBuf> {
    std::env::var_os("HOST_SETTINGS_FILE").map(PathBuf::from)
}

/// FSR 4 upscales in place of Metal's scaler (the launcher's `fsr4`).
pub fn fsr4() -> bool {
    std::env::var_os("GRAPHICS_LAYER_FSR4_ROOT").is_some()
}

/// The counter of frames a second.
pub fn panel() -> bool {
    is_on("HOST_PANEL")
}

/// Whether the layer was given a folder for captures of Metal's.
pub fn captures_are_asked_for() -> bool {
    std::env::var_os("GRAPHICS_LAYER_METAL_CAPTURE").is_some_and(|folder| !folder.is_empty())
}
