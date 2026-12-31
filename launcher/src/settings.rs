//! The player's settings: `settings.toml` in the run folder. What it leaves out is as below; a
//! name it does not know is an error, so a slip of the pen is not silent.
use serde::Deserialize;
use std::error::Error;
use std::fmt;
use std::io::ErrorKind;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The sizes the game has a mode for.
const MODES: [Size; 5] = [of(1280, 720), of(1664, 936), of(1920, 1080), of(2560, 1440), of(3840, 2160)];

/// In the file as `"2560x1440"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

const fn of(width: u32, height: u32) -> Size {
    Size { width, height }
}

impl TryFrom<String> for Size {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let read = |text: &str| text.parse::<u32>().ok();
        let sides = text.split_once('x').and_then(|(width, height)| Some(of(read(width)?, read(height)?)));
        sides.ok_or_else(|| format!("{text}: a size is written like 2560x1440"))
    }
}

impl fmt::Display for Size {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{}x{}", self.width, self.height)
    }
}

/// Who makes the frame between: in the file as `"ours"` or `"metal"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Interpolator {
    /// The layer's own, made for this game: it knows the engine's cameras and the car the player drives.
    Ours,
    /// Apple's MetalFX frame interpolator.
    Metal,
}

/// The console the game takes itself to be on: in the file as `"x"` or `"s"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Console {
    /// The Series X, 16 GB: the game then takes about 18 GB of the Mac's memory.
    X,
    /// The Series S, 10 GB: the game's own smaller pools and nearer distances, about 3 GB less.
    S,
}

/// The Series X where the Mac has the memory for it: 24 GB or more.
fn console_of_this_mac() -> Console {
    let bytes = of_the_system("hw.memsize").and_then(|bytes| bytes.parse::<u64>().ok());
    if bytes.is_some_and(|bytes| bytes < 24 << 30) { Console::S } else { Console::X }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// How many programs are converted at once, each by a process that takes a core. A first
    /// start is as much faster as there are more.
    pub converters: NonZeroUsize,
    /// The size of the picture the game puts out, one of its modes.
    pub shown: Size,
    /// The size the game draws; Apple's upscaler makes the shown one of it.
    pub drawn: Size,
    /// Off: the game draws two thirds of the shown size a side, for its own upscaler.
    pub upscaler: bool,
    /// Which console the game is told it runs on. Left out: by the Mac's memory.
    pub console: Console,
    /// With the Series X: the game keeps the Series S sizes of memory (its pool of pages 3,977 MiB in place of
    /// 6,236) and is the Series X in all else, about 3 GB less. Nothing with the Series S, which has them.
    pub small_memory: bool,
    /// How many of the people and of the cars the game wants are there, 0 to 1.
    pub people: f32,
    pub cars: f32,
    /// The least anisotropic filtering of the ground, 1 to 16: road and pavement stay sharp
    /// further away for some GPU time. 1 is the game's own.
    pub least_anisotropy: u8,
    /// The game's ray tracing: its light from all around, and its reflections. Off, and on a GPU without
    /// Apple's ray tracing of the M3 and later, the programs that trace are left out.
    pub rays: bool,
    /// Every pipeline is built before the player plays. Without it only those a run has drawn
    /// with are, and any other in its first draw: for trying shaders, which change.
    pub everything_ahead: bool,
    /// A frame made up between each two of the game's.
    pub frames_between: bool,
    /// Who makes it. F10 in the game goes from this one to Metal's, to none, and back.
    pub interpolator: Interpolator,
    /// Light above the desktop's white, on a screen that has it (HDR): the game's own curve ends
    /// at what the screen can show.
    pub hdr: bool,
    /// The counter of frames a second in the corner of the picture.
    pub panel: bool,
    /// The folder where the trainer menu (F4) was built; without it there is none.
    pub trainer: Option<PathBuf>,
    /// The model Lucia is made with instead of her own: the hash of its name, 16 digits.
    pub lucia_as: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        let half = NonZeroUsize::new(performance_cores() / 2).unwrap_or(NonZeroUsize::MIN);
        Self {
            converters: half,
            shown: of(2560, 1440),
            drawn: of(1344, 756),
            upscaler: true,
            console: console_of_this_mac(),
            small_memory: false,
            people: 0.5,
            cars: 0.5,
            least_anisotropy: 1,
            rays: true,
            everything_ahead: true,
            frames_between: true,
            interpolator: Interpolator::Ours,
            hdr: false,
            panel: true,
            trainer: None,
            lucia_as: None,
        }
    }
}

impl Settings {
    fn checked(self) -> Result<Self, String> {
        let Size { width, height } = self.drawn;
        if !MODES.contains(&self.shown) {
            let modes = MODES.map(|mode| mode.to_string()).join(", ");
            return Err(format!("shown = {}: the game has only {modes}", self.shown));
        }
        let has_its_shape = width * self.shown.height == height * self.shown.width;
        if width == 0 || width > self.shown.width || width % 2 != 0 || height % 2 != 0 || !has_its_shape {
            return Err(format!("drawn = {}: even sides, in the shape of {} and no larger", self.drawn, self.shown));
        }
        if [self.people, self.cars].iter().any(|share| !(0.0..=1.0).contains(share)) {
            return Err("people and cars: from 0 to 1".into());
        }
        if !(1..=16).contains(&self.least_anisotropy) {
            return Err("least_anisotropy: from 1 to 16".into());
        }
        if self.lucia_as.as_ref().is_some_and(|model| model.len() != 16 || u64::from_str_radix(model, 16).is_err()) {
            return Err("lucia_as: 16 digits, 0 to 9 and a to f".into());
        }
        Ok(self)
    }
}

fn of_the_system(name: &str) -> Option<String> {
    let said = Command::new("/usr/sbin/sysctl").args(["-n", name]).output().ok()?;
    said.status.success().then(|| String::from_utf8_lossy(&said.stdout).trim().to_owned())
}

/// All but the efficiency cores: some Macs have two kinds above those.
fn performance_cores() -> usize {
    let kinds = (0..).map_while(|kind| {
        let name = of_the_system(&format!("hw.perflevel{kind}.name"))?;
        let count = of_the_system(&format!("hw.perflevel{kind}.physicalcpu"))?.parse().ok()?;
        Some((name, count))
    });
    kinds.filter(|(name, _)| name != "Efficiency").map(|(_, count): (_, usize)| count).sum()
}

/// Nothing is written: without a file all is as above.
pub fn read(file: &Path) -> Result<Settings, Box<dyn Error>> {
    match std::fs::read_to_string(file) {
        Ok(text) => {
            let read = toml::from_str::<Settings>(&text).map_err(|why| why.to_string()).and_then(Settings::checked);
            read.map_err(|why| format!("{}: {why}", file.display()).into())
        }
        Err(why) if why.kind() == ErrorKind::NotFound => Ok(Settings::default()),
        Err(why) => Err(format!("{}: {why}", file.display()).into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_left_out_is_as_before_and_what_is_not_known_is_refused() {
        let read: Settings = toml::from_str("converters = 5\npanel = false").unwrap();
        assert_eq!(read, Settings { converters: NonZeroUsize::new(5).unwrap(), panel: false, ..Settings::default() });
        let read: Settings = toml::from_str("shown = \"1920x1080\"\ndrawn = \"1280x720\"").unwrap();
        assert_eq!(read.checked().map(|read| (read.shown.to_string(), read.drawn)), Ok(("1920x1080".to_owned(), of(1280, 720))));
        assert!(Settings::default().checked().is_ok());
        for (shown, drawn) in [(of(1600, 900), of(1280, 720)), (of(2560, 1440), of(1344, 840)), (of(1280, 720), of(1344, 756))] {
            assert!(Settings { shown, drawn, ..Settings::default() }.checked().is_err(), "{shown} {drawn}");
        }
        for (least_anisotropy, is_one) in [(0, false), (1, true), (16, true), (17, false)] {
            assert_eq!(Settings { least_anisotropy, ..Settings::default() }.checked().is_ok(), is_one, "{least_anisotropy}");
        }
        for (model, is_one) in [("8cfeeb080b4bd49e", true), ("8cfeeb08", false), ("the woman of the ", false)] {
            assert_eq!(Settings { lucia_as: Some(model.into()), ..Settings::default() }.checked().is_ok(), is_one, "{model}");
        }
        let read: Settings = toml::from_str("console = \"s\"").unwrap();
        assert_eq!(read, Settings { console: Console::S, ..Settings::default() });
        let read: Settings = toml::from_str("interpolator = \"metal\"").unwrap();
        assert_eq!(read, Settings { interpolator: Interpolator::Metal, ..Settings::default() });
        assert_eq!(Settings::default().interpolator, Interpolator::Ours);
        for wrong in ["convertors = 5", "converters = 0", "panel = \"yes\"", "shown = \"1440p\"", "interpolator = \"apple\""] {
            assert!(toml::from_str::<Settings>(wrong).is_err(), "{wrong}");
        }
    }
}
