//! Starts a program, the game or the trial, in Wine with the host around it.
//!
//! Nothing is written into the program's folder: Wine runs a copy from the run folder, with
//! the program's folder as the current one, where the game's own libraries are found.
//!
//! Started without a word from inside an app's bundle it is the app (`app`), which asks the user for
//! all that the words say otherwise.
mod app;
mod guard;
mod icon;
mod program_copy;
mod progress_window;
mod settings;
mod trainer;

use guard::Guard;
use lexopt::prelude::*;
use progress_window::Progress;
use settings::{Console, Interpolator, Settings};

/// What the graphics layer reads to make the frames between itself, as they were confirmed in play on 30 Dec 2026:
/// the mask that asks whether the two ends move alike, the engine's cameras, the kernels, both fields, the other
/// picture, the fused passes, and presents paced by the screen. Without the first the layer asks Metal's interpolator.
const OUR_INTERPOLATOR: [(&str, &str); 8] = [
    ("GRAPHICS_LAYER_OWN_FRAMES_BETWEEN", "1"),
    ("GRAPHICS_LAYER_OWN_BETWEEN_VARIANT", "183"),
    ("GRAPHICS_LAYER_ENGINE_CAMERAS", "1"),
    ("GRAPHICS_LAYER_OWN_BETWEEN_BY_KERNELS", "1"),
    ("GRAPHICS_LAYER_OWN_BETWEEN_TWO_FIELDS", "1"),
    ("GRAPHICS_LAYER_OWN_BETWEEN_OTHER_PICTURE", "1"),
    ("GRAPHICS_LAYER_OWN_BETWEEN_FUSED", "1"),
    ("GRAPHICS_LAYER_PACE_BY_THE_SCREEN", "1"),
];
use trainer::Trainer;
use std::error::Error;
use std::ffi::OsString;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::mpsc;

const USAGE: &str = "host-launcher --wine <wine> --host <folder of build.sh> --run <folder for all that is written> \
[--converter <Apple's libmetalirconverter.dylib>] [--light-packs <folder>] [--saves-from <folder>] <program> [its own words]";

struct Start {
    wine: PathBuf,
    host: PathBuf,
    run: PathBuf,
    /// A program without graphics needs none.
    converter: Option<PathBuf>,
    /// What the program's own files have given back lies there.
    light_packs: Option<PathBuf>,
    /// Saves of the host before this one, copied where this one has none yet.
    saves_from: Option<PathBuf>,
    program: PathBuf,
    /// The program's own.
    words: Vec<OsString>,
    /// What the app tells the game besides: the scripts set it before they call.
    told_besides: Vec<(&'static str, PathBuf)>,
    /// Where the game's output goes when nobody reads ours: the app has no terminal.
    output: Option<std::fs::File>,
}

/// What the user sees of a start before the game has a window.
trait Shown {
    /// The shaders converted ahead, until the sender of `progress` is gone.
    fn shaders(&mut self, progress: &mpsc::Receiver<Progress>, game: &Path, icon: Option<&Path>);

    /// Only Wine's own start is left, and then the game's window.
    fn the_game_is_next(&mut self) {}
}

/// The window with the game's splash, for a start by words.
struct Splash;

impl Shown for Splash {
    fn shaders(&mut self, progress: &mpsc::Receiver<Progress>, game: &Path, icon: Option<&Path>) {
        progress_window::show_until_the_end(progress, game, icon);
    }
}

fn asked() -> Result<Start, Box<dyn Error>> {
    let (mut wine, mut host, mut run, mut program, mut own_words) = (None, None, None, None, Vec::new());
    let (mut converter, mut light_packs, mut saves_from) = (None, None, None);
    let mut words = lexopt::Parser::from_env();
    while let Some(word) = words.next()? {
        let path = match word {
            Long("wine") => &mut wine,
            Long("host") => &mut host,
            Long("run") => &mut run,
            Long("converter") => &mut converter,
            Long("light-packs") => &mut light_packs,
            Long("saves-from") => &mut saves_from,
            Value(path) => {
                program = Some(PathBuf::from(path));
                own_words.extend(words.raw_args()?);
                break;
            }
            _ => return Err(word.unexpected().into()),
        };
        *path = Some(PathBuf::from(words.value()?));
    }
    match (wine, host, run, program) {
        (Some(wine), Some(host), Some(run), Some(program)) => {
            std::fs::create_dir_all(&run)?;
            let whole = |path: Option<PathBuf>| path.map(|path| path.canonicalize()).transpose();
            let (converter, light_packs, saves_from) = (whole(converter)?, whole(light_packs)?, whole(saves_from)?);
            let [host, run, program] = [host, run, program].map(|path| path.canonicalize());
            Ok(Start {
                wine,
                host: host?,
                run: run?,
                converter,
                light_packs,
                saves_from,
                program: program?,
                words: own_words,
                told_besides: Vec::new(),
                output: None,
            })
        }
        _ => Err(USAGE.into()),
    }
}

impl Start {
    fn prefix(&self) -> PathBuf {
        self.run.join("prefix")
    }

    /// What the game keeps on this machine besides its saves.
    fn local_folder(&self) -> PathBuf {
        self.run.join("local")
    }

    /// What the host writes for itself: the converted programs and its reports.
    fn own_folder(&self) -> PathBuf {
        self.run.join("own")
    }

    /// For the layer's book of frames, `book.txt`, and the files it lays beside it.
    fn frames_folder(&self) -> PathBuf {
        self.own_folder().join("frames")
    }

    /// Without the frames of the run before; only its files are taken away.
    fn make_the_frames_folder(&self) -> std::io::Result<()> {
        let folder = self.frames_folder();
        std::fs::create_dir_all(&folder)?;
        for old in std::fs::read_dir(&folder)? {
            let old = old?;
            if old.file_type()?.is_file() {
                std::fs::remove_file(old.path())?;
            }
        }
        Ok(())
    }

    /// The console's drives by the names the game has for them. Its drive for the developers,
    /// D:, is on no console of a player.
    fn drives(&self) -> [(&'static str, PathBuf); 3] {
        // The installed game, what it may lose at any time, and what stays.
        [("g:", self.game_folder().to_path_buf()), ("t:", self.run.join("temporary")), ("p:", self.local_folder())]
    }

    fn game_folder(&self) -> &Path {
        self.program.parent().unwrap_or(Path::new("/"))
    }

    fn wine(&self, guard: &Guard, settings: &Settings, trainer: Option<&Trainer>, icon: Option<&Path>) -> Command {
        let mut wine = guard.around(&self.wine);
        wine.env("WINEPREFIX", self.prefix())
            .env("WINEDLLPATH", self.host.join("wine"))
            // No .NET, no browser, no debugger window; the controllers' module is ours.
            .env("WINEDLLOVERRIDES", "mscoree,mshtml=;winedbg.exe=d;gameinput=n")
            // The game puts names right behind it, in a room of 256 bytes.
            .env("HOST_LOCAL_FOLDER", "P:\\")
            .env("HOST_OWN_FOLDER", format!("Z:{}", self.own_folder().display()))
            .env("GRAPHICS_LAYER_FRAME_BOOK", format!("Z:{}", self.frames_folder().join("book.txt").display()))
            .env("HOST_SAVES_FOLDER", format!("Z:{}", self.run.join("saves").display()))
            .env("HOST_CONVERTER_PROGRAM", self.host.join("host-converter"))
            .env("HOST_CONVERTERS", settings.converters.to_string())
            .env("HOST_SHOWN_SIZE", settings.shown.to_string())
            .env("HOST_PEOPLE", settings.people.to_string())
            .env("HOST_CARS", settings.cars.to_string())
            .env("HOST_DRAW_DISTANCE", settings.draw_distance.to_string())
            .env("HOST_LEAST_ANISOTROPY", settings.least_anisotropy.to_string())
            .env("HOST_CONSOLE", if settings.console == Console::S { "s" } else { "x" })
            .env(
                "HOST_BUDGETS",
                std::env::var("HOST_BUDGETS").unwrap_or_else(|_| {
                    if settings.small_memory && settings.console == Console::X { "s" } else { "x" }.into()
                }),
            )
            .env("HOST_RAYS", u8::from(settings.rays).to_string())
            .env("HOST_EVERYTHING_AHEAD", u8::from(settings.everything_ahead).to_string())
            .env("HOST_FRAMES_BETWEEN", u8::from(settings.frames_between).to_string())
            .env("HOST_HDR", u8::from(settings.hdr).to_string())
            .env("HOST_PANEL", u8::from(settings.panel).to_string())
            .env("HOST_SETTINGS_FILE", format!("Z:{}", self.run.join("settings.toml").display()))
            .env("WINEMSYNC", "1")
            // Our Wine's sound driver (WinMac's patches): the milliseconds it holds in reserve, so that a
            // late wake does not run the stream dry; and it says where one did.
            .env("WINMAC_AUDIO_CUSHION_MS", "20")
            .env("WINMAC_AUDIO_DIAG", "1")
            .env("FEX_MULTIBLOCK", "1")
            .env("FEX_DISKCACHE", "1")
            .env("FEX_DISKCACHEMAXFILESIZE", (4_u64 << 30).to_string())
            // It ends at 2048 pages of code, and the game has over ten times that.
            .env("FEX_DISABLEL2CACHE", "1");
        if settings.frames_between && settings.interpolator == Interpolator::Ours {
            // A value set before the launcher was called stays: a run can try another.
            for (name, value) in OUR_INTERPOLATOR {
                if std::env::var_os(name).is_none() {
                    wine.env(name, value);
                }
            }
        }
        // The larger pool is the Series X's: the smaller sizes, by either setting, stay as they are.
        let has_the_pool_of_the_larger = settings.console == Console::X && !settings.small_memory && std::env::var_os("HOST_BUDGETS").is_none();
        if has_the_pool_of_the_larger && std::env::var_os("HOST_POOL_MIB").is_none() && std::env::var_os("HOST_POOL_LESS_MIB").is_none() {
            wine.env("HOST_POOL_MIB", settings.streaming_pool_mib.to_string());
        }
        // A value set before the launcher was called stays, as above.
        if std::env::var_os("GRAPHICS_LAYER_RAYS_KEPT_MIB").is_none() {
            wine.env("GRAPHICS_LAYER_RAYS_KEPT_MIB", settings.ray_structures_kept_mib.to_string());
        }
        if settings.upscaler {
            wine.env("HOST_DRAWN_SIZE", settings.drawn.to_string());
        }
        // A value set before the launcher was called stays, as above.
        if !settings.console_order && std::env::var_os("GRAPHICS_LAYER_DISPATCHES_IN_ORDER").is_none() {
            wine.env("GRAPHICS_LAYER_DISPATCHES_IN_ORDER", "0");
        }
        if let Some(converter) = &self.converter {
            // The name the kept converter reads.
            wine.env("WINMAC_MSC_LIB", converter);
        }
        // The prepared port lies beside the other tools (`graphics-layer/metal/fsr4-prepare.sh`).
        let fsr4 = self.converter.as_deref().and_then(Path::parent).map(|tools| tools.join("fsr4"));
        match fsr4.filter(|_| settings.fsr4 && settings.upscaler) {
            Some(prepared) if prepared.join("build/.prepared-for-the-layer-1").is_file() => {
                wine.env("GRAPHICS_LAYER_FSR4_ROOT", prepared);
            }
            Some(prepared) => eprintln!("fsr4 = true, and {} is not prepared: Apple's upscaler upscales", prepared.display()),
            None => {}
        }
        let controls = self.run.join("controls.toml");
        if controls.is_file() {
            wine.env("HOST_CONTROLS", format!("Z:{}", controls.display()));
        }
        if let Some(packs) = &self.light_packs {
            wine.env("HOST_LIGHT_PACKS", format!("Z:{}", packs.display()));
        }
        if let Some(saves) = &self.saves_from {
            wine.env("HOST_SAVES_FROM", format!("Z:{}", saves.display()));
        }
        if let Some(model) = &settings.lucia_as {
            wine.env("HOST_LUCIA_AS", model);
        }
        if let Some(icon) = icon {
            wine.env("HOST_ICON", icon);
        }
        wine.env("HOST_SPLASH", self.game_folder().join(progress_window::SPLASH));
        if let Some(trainer) = trainer {
            // The menu's name for its picture, and the layer's, which opens it on the macOS side.
            wine.env("HOST_TRAINER", format!("Z:{}", trainer.folder.display()))
                .env("MENU_PICTURE", format!("Z:{}", trainer.picture().display()))
                .env("WINMAC_METAL_PICTURE", trainer.picture());
        }
        if std::env::var_os("WINEDEBUG").is_none() {
            wine.env("WINEDEBUG", "-all");
        }
        for (name, value) in &self.told_besides {
            wine.env(name, value);
        }
        wine
    }

    /// Converts what the game's own files say of its programs, before the game waits for them. What
    /// is there already costs under a second.
    fn convert_ahead(&self, guard: &Guard, icon: Option<&Path>, shown: &mut dyn Shown) -> Result<(), Box<dyn Error>> {
        let (Some(converter), Some(light_packs)) = (&self.converter, &self.light_packs) else { return Ok(()) };
        let mut ahead = guard.around(&self.host.join("host-ahead"));
        ahead.env("HOST_CONVERTER_PROGRAM", self.host.join("host-converter")).env("WINMAC_MSC_LIB", converter);
        ahead.arg("--game").arg(self.game_folder()).arg("--own").arg(self.own_folder()).arg("--light-packs").arg(light_packs);
        let mut ahead = ahead.stdout(Stdio::piped()).spawn()?;
        let lines = BufReader::new(ahead.stdout.take().ok_or("the converter says nothing")?).lines();
        let (sender, progress) = mpsc::channel();
        let reader = std::thread::spawn(move || {
            for line in lines.map_while(Result::ok) {
                match Progress::of(&line) {
                    // The other end stays until this one is gone.
                    Some(progress) => drop(sender.send(progress)),
                    None => println!("{line}"),
                }
            }
        });
        shown.shaders(&progress, self.game_folder(), icon);
        reader.join().map_err(|_| "the thread that reads the progress has failed")?;
        ahead.wait()?.success().then_some(()).ok_or("the programs were not converted ahead".into())
    }

    /// A prefix with the host's modules where Wine looks for those of the system.
    fn make_prefix(&self, mut wine: Command) -> Result<(), Box<dyn Error>> {
        let system = self.prefix().join("drive_c/windows/system32");
        if !system.is_dir() && !wine.args(["wineboot", "-i"]).status()?.success() {
            return Err("Wine cannot make its prefix".into());
        }
        for (name, folder) in self.drives() {
            std::fs::create_dir_all(&folder)?;
            let link = self.prefix().join("dosdevices").join(name);
            if link.symlink_metadata().is_ok() {
                std::fs::remove_file(&link)?;
            }
            std::os::unix::fs::symlink(folder, link)?;
        }
        for module in std::fs::read_dir(self.host.join("system32"))? {
            let module = module?;
            std::fs::copy(module.path(), system.join(module.file_name()))?;
        }
        Ok(())
    }
}

/// Runs the program until it ends.
fn play(start: &Start, shown: &mut dyn Shown) -> Result<ExitCode, Box<dyn Error>> {
    let settings = settings::read(&start.run.join("settings.toml"))?;
    let guard = Guard::new(start.game_folder(), &start.run, start.light_packs.as_deref())?;
    std::fs::create_dir_all(start.local_folder())?;
    std::fs::create_dir_all(start.own_folder())?;
    start.make_the_frames_folder()?;
    let copy = start.run.join(start.program.file_name().ok_or(USAGE)?);
    program_copy::make(&start.program, &copy)?;
    let icon = icon::make(start.game_folder(), &start.own_folder());
    start.convert_ahead(&guard, icon.as_deref(), shown)?;
    let refusals = guard.listen()?;
    let trainer = settings.trainer.as_deref().map(|built| Trainer::copy(built, &start.run)).transpose()?;
    let wine = || start.wine(&guard, &settings, trainer.as_ref(), icon.as_deref());
    start.make_prefix(wine())?;
    let mut game = wine();
    if let Some(output) = &start.output {
        game.stdout(output.try_clone()?).stderr(output.try_clone()?);
    }
    shown.the_game_is_next();
    let end = game.arg(copy).args(&start.words).current_dir(start.game_folder()).status()?;
    std::fs::write(start.own_folder().join("refused_writes.txt"), refusals.end()?)?;
    // A program that a signal ended has no code of its own.
    Ok(end.code().and_then(|code| u8::try_from(code).ok()).map_or(ExitCode::FAILURE, ExitCode::from))
}

fn main() -> Result<ExitCode, Box<dyn Error>> {
    match app::asked_for() {
        Some(app) => Ok(app.run()),
        None => play(&asked()?, &mut Splash),
    }
}
