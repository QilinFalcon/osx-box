//! The menu of settings over the game's picture (F10): what holds now is changed at once, what the launcher reads
//! is written into the player's `settings.toml` and holds from the next start. The layer draws it
//! (`NativeLibrary::show_menu`); the keys come from the game's window, which hears none of them while it is open.
use super::with_the_layer;
use crate::settings;
use std::sync::{Mutex, PoisonError};
use windows_sys::Win32::UI::WindowsAndMessaging::{WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN};

const F10: usize = 0x79;
const ESCAPE: usize = 0x1B;
const LEFT: usize = 0x25;
const UP: usize = 0x26;
const RIGHT: usize = 0x27;
const DOWN: usize = 0x28;
const WAS_DOWN: isize = 1 << 30;

/// A row whose value holds from the next start: its name in `settings.toml` and the values it goes through, as
/// they are written there and as they are shown.
struct Kept {
    name: &'static str,
    shown_as: &'static str,
    values: &'static [(&'static str, &'static str)],
    /// Which of `values` this run was started with.
    of_this_run: fn() -> usize,
    /// Another name the row sets, with its value for each of `values`.
    second: Option<(&'static str, &'static [&'static str])>,
}

const ON_OR_OFF: &[(&str, &str)] = &[("false", "Off"), ("true", "On")];

const KEPT: &[Kept] = &[
    Kept {
        name: "upscaler",
        shown_as: "Upscaler",
        values: &[("false", "Game's own"), ("true", "MetalFX"), ("true", "FSR 4")],
        of_this_run: || match (settings::drawn_size().is_some(), settings::fsr4()) {
            (false, _) => 0,
            (true, false) => 1,
            (true, true) => 2,
        },
        second: Some(("fsr4", &["false", "false", "true"])),
    },
    Kept { name: "hdr", shown_as: "HDR", values: ON_OR_OFF, of_this_run: || usize::from(settings::hdr()), second: None },
    Kept { name: "rays", shown_as: "Ray tracing", values: ON_OR_OFF, of_this_run: || usize::from(settings::rays()), second: None },
    Kept {
        name: "console",
        shown_as: "Console",
        values: &[("\"x\"", "Series X"), ("\"s\"", "Series S")],
        of_this_run: || usize::from(settings::smaller_console()),
        second: None,
    },
];

/// The rows that hold at once come first.
const ROWS_OF_NOW: usize = 2;

/// The ways frames between are made, as the layer numbers them, with their names: the layer's own interpolator is
/// way 0 only in a run that was started with frames between.
fn ways_of_frames_between() -> &'static [(u64, &'static str)] {
    match settings::frames_between() {
        // Way 3: ps5-fgng's passes, only where their source was given to the layer (`GRAPHICS_LAYER_FGNG_ROOT`).
        true if std::env::var_os("GRAPHICS_LAYER_FGNG_ROOT").is_some() => &[(0, "Custom (fast)"), (1, "MetalFX"), (3, "PS5 mod (ps5-fgng)"), (2, "Off")],
        true => &[(0, "Custom (fast)"), (1, "MetalFX"), (2, "Off")],
        false => &[(0, "Off"), (1, "MetalFX")],
    }
}

/// Where in `ways_of_frames_between` the way held now stands.
fn way_held() -> usize {
    let held = with_the_layer::way_of_frames_between();
    ways_of_frames_between().iter().position(|&(way, _)| way == held).unwrap_or(0)
}

struct Menu {
    is_open: bool,
    selected: usize,
    /// Which value each row of `KEPT` holds for the next start.
    kept: Vec<usize>,
    /// What could not be written, said in the menu.
    not_written: Option<String>,
}

static MENU: Mutex<Option<Menu>> = Mutex::new(None);

impl Menu {
    fn new() -> Self {
        Self { is_open: false, selected: 0, kept: KEPT.iter().map(|row| (row.of_this_run)()).collect(), not_written: None }
    }

    fn text(&self) -> String {
        let mut text = String::from("Settings\n");
        text += &format!("Frame generation\t{}\n", ways_of_frames_between()[way_held()].1);
        text += &format!("FPS panel\t{}\n", if with_the_layer::panel_is_shown() { "On" } else { "Off" });
        text += "#Needs a restart\n";
        for (row, &held) in KEPT.iter().zip(&self.kept) {
            let changed = if held == (row.of_this_run)() { "" } else { "  ·  after restart" };
            text += &format!("{}\t{}{changed}\n", row.shown_as, row.values[held].1);
        }
        text += match &self.not_written {
            Some(why) => why,
            None => "↑ ↓  select     ← →  change     F10  close",
        };
        text
    }

    fn show(&self) {
        let text = self.text();
        with_the_layer::show_menu(self.is_open.then_some((&text, self.selected as u32)));
    }

    fn change(&mut self, step: usize) {
        match self.selected {
            0 => {
                let ways = ways_of_frames_between();
                with_the_layer::hold_the_way_of_frames_between(ways[(way_held() + step) % ways.len()].0);
            }
            1 => with_the_layer::turn_the_panel(),
            row => {
                let row = row - ROWS_OF_NOW;
                let values = KEPT[row].values;
                self.kept[row] = (self.kept[row] + step) % values.len();
                let held = self.kept[row];
                let second = KEPT[row].second.map_or(Ok(()), |(name, values)| write(name, values[held]));
                self.not_written = write(KEPT[row].name, values[held].0).and(second).err();
            }
        }
    }
}

/// `name = value` in the player's settings: in place of the line that sets `name`, or as a new last line.
fn written(text: &str, name: &str, value: &str) -> String {
    let sets_it = |line: &str| line.split_once('=').is_some_and(|(before, _)| before.trim() == name);
    let line = format!("{name} = {value}");
    let mut lines: Vec<&str> = text.lines().collect();
    match lines.iter().position(|line| sets_it(line)) {
        Some(at) => lines[at] = &line,
        None => lines.push(&line),
    }
    lines.join("\n") + "\n"
}

fn write(name: &str, value: &str) -> Result<(), String> {
    let file = settings::file().ok_or("Not kept: the launcher named no settings file.")?;
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    std::fs::write(&file, written(&text, name, value)).map_err(|why| format!("Not kept: {why}"))?;
    eprintln!("host: the menu wrote {name} = {value} for the next start");
    Ok(())
}

/// A message of the game's window. True: it was the menu's, and the game does not hear it.
pub fn heard(message: u32, key: usize, second: isize) -> bool {
    let is_down = matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN);
    if !is_down && message != WM_KEYUP {
        return false;
    }
    let mut menu = MENU.lock().unwrap_or_else(PoisonError::into_inner);
    let menu = menu.get_or_insert_with(Menu::new);
    let opens_or_closes = key == F10 || menu.is_open && key == ESCAPE;
    if !opens_or_closes && !(menu.is_open && matches!(key, LEFT | UP | RIGHT | DOWN)) {
        return false;
    }
    if !is_down {
        return true;
    }
    let rows = ROWS_OF_NOW + KEPT.len();
    match key {
        _ if opens_or_closes => {
            if second & WAS_DOWN != 0 {
                return true;
            }
            menu.is_open = !menu.is_open;
        }
        UP => menu.selected = (menu.selected + rows - 1) % rows,
        DOWN => menu.selected = (menu.selected + 1) % rows,
        LEFT => {
            let values = match menu.selected.checked_sub(ROWS_OF_NOW) {
                Some(row) => KEPT[row].values.len(),
                None => ways_of_frames_between().len(),
            };
            menu.change(values - 1);
        }
        _ => menu.change(1),
    }
    menu.show();
    true
}

#[cfg(test)]
mod tests {
    use super::written;

    #[test]
    fn a_setting_is_written_in_place_of_its_line_or_as_a_new_one() {
        let text = "# mine\nconsole = \"s\"\nhdr = true\n";
        assert_eq!(written(text, "hdr", "false"), "# mine\nconsole = \"s\"\nhdr = false\n");
        assert_eq!(written(text, "rays", "false"), "# mine\nconsole = \"s\"\nhdr = true\nrays = false\n");
        assert_eq!(written("hdr_more = 1", "hdr", "true"), "hdr_more = 1\nhdr = true\n");
    }
}
