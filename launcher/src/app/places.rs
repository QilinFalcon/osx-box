//! Where the app finds what it was made with, its bundle, and where it keeps what it writes:
//! `~/Library/Application Support/<its name>`. No file of the game is in either.
use std::path::{Path, PathBuf};

/// `<Name>.app/Contents/Resources`, as `launcher/scripts/bundle.sh` fills it.
pub struct Bundle {
    resources: PathBuf,
}

impl Bundle {
    /// The bundle `program` lies in, at `Contents/MacOS`.
    pub fn around(program: &Path) -> Option<Self> {
        let macos = program.parent()?;
        let contents = macos.parent()?;
        let is_one = macos.file_name()? == "MacOS" && contents.file_name()? == "Contents";
        is_one.then(|| Self { resources: contents.join("Resources") })
    }

    /// A build folder of `xbox-host/build.sh`.
    pub fn host(&self) -> PathBuf {
        self.resources.join("host")
    }

    pub fn wine(&self) -> PathBuf {
        self.resources.join("wine-arm64/bin/wine")
    }

    pub fn bcpack_tables(&self) -> PathBuf {
        self.resources.join("bcpack-tables.bin")
    }

    /// The converter of the game's data, `light-packs` of `asset-converter`.
    pub fn data_converter(&self) -> PathBuf {
        self.resources.join("light-packs")
    }

    /// The shaders of the frames between.
    pub fn fgng(&self) -> PathBuf {
        self.resources.join("fgng-ps5")
    }

    /// The program of the app's screens (`launcher/screen`), beside the launcher.
    pub fn screen(&self) -> PathBuf {
        self.resources.with_file_name("MacOS").join("screen")
    }

    /// Apple's shader converter, where the bundle was made with one.
    pub fn shader_converter(&self) -> PathBuf {
        self.resources.join(SHADER_CONVERTER)
    }
}

pub const SHADER_CONVERTER: &str = "libmetalirconverter.dylib";

/// Where Apple's installer of the Metal Shader Converter puts the library.
const INSTALLED_CONVERTERS: [&str; 2] = ["/usr/local/lib", "/opt/metal-shaderconverter/lib"];

/// The first shader converter that `is_there`: the bundle's own, then an installed one.
pub fn shader_converter(bundle: &Bundle, is_there: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let installed = INSTALLED_CONVERTERS.map(|folder| Path::new(folder).join(SHADER_CONVERTER));
    std::iter::once(bundle.shader_converter()).chain(installed).find(|file| is_there(file))
}

/// The folder of all the app writes.
pub struct Kept {
    folder: PathBuf,
}

impl Kept {
    pub fn of(home: &Path, name: &str) -> Self {
        Self { folder: home.join("Library/Application Support").join(name) }
    }

    /// The run folder: saves, settings, Wine's prefix and the host's own files.
    pub fn run(&self) -> PathBuf {
        self.folder.join("run")
    }

    pub fn remembered(&self) -> PathBuf {
        self.folder.join("places.txt")
    }
}

/// The folder of the light packs as `launcher/scripts/places.sh` has it: beside the game's program.
pub fn light_packs_beside(game: &Path) -> PathBuf {
    game.join(LIGHT_PACKS)
}

/// The folder of the light packs for a folder the user chose on another disk: the folder itself
/// where it is one of light packs already, else one of its own inside.
pub fn light_packs_in(chosen: &Path) -> PathBuf {
    if chosen.file_name().is_some_and(|name| name == LIGHT_PACKS) { chosen.to_path_buf() } else { chosen.join(LIGHT_PACKS) }
}

const LIGHT_PACKS: &str = "light-packs";

/// What the user chose, kept between starts: a line each, a name and a path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Remembered {
    /// The folder with the game's program.
    pub game: Option<PathBuf>,
    pub light_packs: Option<PathBuf>,
    /// The converter came to its end for these two.
    pub is_converted: bool,
}

impl Remembered {
    pub fn read(text: &str) -> Self {
        let mut remembered = Self::default();
        for line in text.lines() {
            match line.split_once(' ') {
                Some(("game", folder)) => remembered.game = Some(PathBuf::from(folder)),
                Some(("light-packs", folder)) => remembered.light_packs = Some(PathBuf::from(folder)),
                Some(("converted", "yes")) => remembered.is_converted = true,
                _ => {}
            }
        }
        remembered
    }

    pub fn written(&self) -> String {
        let line = |name: &str, folder: &Option<PathBuf>| folder.as_ref().map_or(String::new(), |folder| format!("{name} {}\n", folder.display()));
        let converted = if self.is_converted { "converted yes\n" } else { "" };
        line("game", &self.game) + &line("light-packs", &self.light_packs) + converted
    }

    /// Another game or another place for its data is not converted yet.
    pub fn with(&self, game: &Path, light_packs: &Path) -> Self {
        let is_same = self.game.as_deref() == Some(game) && self.light_packs.as_deref() == Some(light_packs);
        Self { game: Some(game.to_path_buf()), light_packs: Some(light_packs.to_path_buf()), is_converted: self.is_converted && is_same }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_in_a_bundle_is_the_app_and_any_other_is_not() {
        let bundle = Bundle::around(Path::new("/Applications/osx-box.app/Contents/MacOS/osx-box")).unwrap();
        assert_eq!(bundle.wine(), Path::new("/Applications/osx-box.app/Contents/Resources/wine-arm64/bin/wine"));
        assert_eq!(bundle.host(), Path::new("/Applications/osx-box.app/Contents/Resources/host"));
        for other in ["/repository/target/release/host-launcher", "/a/MacOS/host-launcher", "host-launcher"] {
            assert!(Bundle::around(Path::new(other)).is_none(), "{other}");
        }
    }

    #[test]
    fn the_bundles_shader_converter_comes_before_an_installed_one() {
        let bundle = Bundle::around(Path::new("/a.app/Contents/MacOS/a")).unwrap();
        let (own, installed, other) = ("/a.app/Contents/Resources/libmetalirconverter.dylib", "/usr/local/lib/libmetalirconverter.dylib", "/opt/metal-shaderconverter/lib/libmetalirconverter.dylib");
        let found = |there: &[&str]| shader_converter(&bundle, |file| there.iter().any(|there| Path::new(there) == file));
        assert_eq!(found(&[own, installed]), Some(PathBuf::from(own)));
        assert_eq!(found(&[other, installed]), Some(PathBuf::from(installed)));
        assert_eq!(found(&[other]), Some(PathBuf::from(other)));
        assert_eq!(found(&[]), None);
    }

    #[test]
    fn all_that_is_written_lies_in_the_users_library() {
        let kept = Kept::of(Path::new("/Users/her"), "osx-box");
        assert_eq!(kept.run(), Path::new("/Users/her/Library/Application Support/osx-box/run"));
        assert_eq!(kept.remembered(), Path::new("/Users/her/Library/Application Support/osx-box/places.txt"));
    }

    #[test]
    fn the_light_packs_lie_beside_the_game_or_in_the_folder_chosen() {
        assert_eq!(light_packs_beside(Path::new("/Games/The Game")), Path::new("/Games/The Game/light-packs"));
        assert_eq!(light_packs_in(Path::new("/Volumes/Fast")), Path::new("/Volumes/Fast/light-packs"));
        assert_eq!(light_packs_in(Path::new("/Volumes/Fast/light-packs")), Path::new("/Volumes/Fast/light-packs"));
    }

    #[test]
    fn what_was_chosen_is_read_as_it_was_written() {
        let remembered = Remembered { game: Some("/Games/The Game".into()), light_packs: Some("/Volumes/Fast disk/light-packs".into()), is_converted: true };
        assert_eq!(remembered.written(), "game /Games/The Game\nlight-packs /Volumes/Fast disk/light-packs\nconverted yes\n");
        assert_eq!(Remembered::read(&remembered.written()), remembered);
        assert_eq!(Remembered::read(""), Remembered::default());
        assert_eq!(Remembered::read("something else\ngame /a\n").game, Some("/a".into()));
    }

    #[test]
    fn another_game_or_another_disk_is_not_converted_yet() {
        let remembered = Remembered { game: Some("/a".into()), light_packs: Some("/a/light-packs".into()), is_converted: true };
        assert!(remembered.with(Path::new("/a"), Path::new("/a/light-packs")).is_converted);
        assert!(!remembered.with(Path::new("/a"), Path::new("/b/light-packs")).is_converted);
        assert!(!remembered.with(Path::new("/c"), Path::new("/a/light-packs")).is_converted);
        assert!(!Remembered::default().with(Path::new("/a"), Path::new("/a/light-packs")).is_converted);
    }
}
