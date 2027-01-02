//! What a screen of the app shows. The flow says it as a `State`; the screen (`launcher/screen`) draws
//! every one of them as the same page: a title, a sentence or two, at most a bar of progress, and the
//! buttons. `Page` is a state in those words. An action of a button comes back by its name.
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Tile {
    pub action: &'static str,
    pub label: &'static str,
}

pub const QUIT: Tile = Tile { action: "quit", label: "Quit" };
pub const CONTINUE: Tile = Tile { action: "continue", label: "Continue" };
pub const CHECK_AGAIN: Tile = Tile { action: "check-again", label: "Check Again" };
const BEGIN: Tile = Tile { action: "begin", label: "Get Started" };

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Ok,
    Warning,
    Missing,
}

/// One thing that was looked at, and what was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub name: &'static str,
    pub mark: Mark,
    pub says: String,
}

#[derive(Debug)]
pub enum State {
    Boot,
    Checks { rows: Vec<Row>, tiles: Vec<Tile> },
    Game { folder: Option<String>, found: Option<Row>, tiles: Vec<Tile> },
    Storage(crate::app::space::Shown),
    Converting { step: u8, title: &'static str, note: &'static str, tiles: Vec<Tile> },
    /// Something stands in the way, in plain words.
    Message { title: &'static str, says: String, tiles: Vec<Tile> },
    Ready { says: &'static str },
}

/// A state as the screen is told it.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Page {
    /// `converting` has the bar; `game` with a folder lets the screen take the game's own picture from it.
    pub screen: &'static str,
    pub title: String,
    pub says: Vec<String>,
    pub tiles: Vec<Tile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// Two converting pages are one screen unless their steps differ.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<u8>,
}

impl State {
    pub fn page(&self) -> Page {
        let page = |screen, title: &str, says: Vec<String>, tiles: &[Tile]| Page {
            screen,
            title: title.to_owned(),
            says,
            tiles: tiles.to_vec(),
            folder: None,
            step: None,
        };
        match self {
            Self::Boot => {
                let says = "You need your own copy of the Xbox game. Setup takes a few minutes, once.";
                page("boot", "Play the game\non your Mac", vec![says.to_owned()], &[BEGIN])
            }
            Self::Checks { rows, tiles } => {
                let found: Vec<_> = rows.iter().filter(|row| row.mark != Mark::Ok).map(|row| row.says.clone()).collect();
                let title = if rows.iter().any(|row| row.mark == Mark::Missing) { "This Mac is missing something" } else { "Before you start" };
                page("message", title, found, tiles)
            }
            Self::Game { folder, found, tiles } => {
                let (title, says) = match found {
                    None if folder.is_some() => ("Looking at your game\u{2026}", Vec::new()),
                    None => ("Where is your game?", vec!["Choose the folder that has your copy of the game. Nothing in it is changed.".to_owned()]),
                    Some(row) if row.mark == Mark::Missing => ("The game isn\u{2019}t in that folder", vec![row.says.clone()]),
                    Some(row) if row.mark == Mark::Warning => ("This is another version of the game", vec![row.says.clone()]),
                    Some(row) => ("Found your game", vec![row.says.clone()]),
                };
                Page { folder: folder.clone(), ..page("game", title, says, tiles) }
            }
            Self::Storage(shown) => {
                let title = if shown.missing_gb == 0 { "Ready to set up" } else { "Not enough space" };
                page("message", title, shown.says.clone(), &shown.tiles)
            }
            Self::Converting { step, title, note, tiles } => Page { step: Some(*step), ..page("converting", title, vec![(*note).to_owned()], tiles) },
            Self::Message { title, says, tiles } => page("message", title, vec![says.clone()], tiles),
            Self::Ready { says } => page("ready", says, Vec::new(), &[]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screen_is_told_a_page_by_its_name() {
        let state = State::Message { title: "The game is running", says: "Close it first.".into(), tiles: vec![CHECK_AGAIN, QUIT] };
        assert_eq!(
            serde_json::to_string(&state.page()).unwrap(),
            r#"{"screen":"message","title":"The game is running","says":["Close it first."],"tiles":[{"action":"check-again","label":"Check Again"},{"action":"quit","label":"Quit"}]}"#
        );
    }

    #[test]
    fn a_check_says_only_what_is_not_well() {
        let row = |mark, says: &str| Row { name: "a thing", mark, says: says.to_owned() };
        let rows = vec![row(Mark::Ok, "fine"), row(Mark::Missing, "not there")];
        let page = State::Checks { rows, tiles: vec![CHECK_AGAIN, QUIT] }.page();
        assert_eq!((page.title.as_str(), page.says), ("This Mac is missing something", vec!["not there".to_owned()]));
    }

    #[test]
    fn the_steps_of_the_converting_are_told_apart() {
        let page = State::Converting { step: 2, title: "Setting up", note: "A note.", tiles: Vec::new() }.page();
        assert_eq!((page.screen, page.step), ("converting", Some(2)));
    }
}
