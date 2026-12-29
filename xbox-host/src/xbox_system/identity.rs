//! Which game this is, by the file of the public GDK that lies beside its executable.
use std::path::Path;
use std::sync::OnceLock;

const FILE: &str = "MicrosoftGame.Config";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Identity {
    pub title: u32,
    pub product: String,
}

fn read(text: &str) -> Option<Identity> {
    let document = roxmltree::Document::parse(text.trim_start_matches('\u{feff}')).ok()?;
    let of = |name| document.root_element().children().find(|node| node.has_tag_name(name))?.text().map(str::trim);
    Some(Identity { title: u32::from_str_radix(of("TitleId")?, 16).ok()?, product: of("StoreId")?.to_owned() })
}

/// The game's folder is the current one when it starts.
pub fn of_the_game() -> &'static Identity {
    static IDENTITY: OnceLock<Identity> = OnceLock::new();
    IDENTITY.get_or_init(|| {
        let found = std::fs::read_to_string(Path::new(FILE)).ok().and_then(|text| read(&text));
        found.unwrap_or_else(|| {
            crate::refusals::refuse("the game's identity", "no MicrosoftGame.Config with TitleId and StoreId lies in its folder");
            Identity::default()
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_and_product_are_read_from_the_games_file() {
        let text = "\u{feff}<?xml version=\"1.0\"?><Game><TitleId>00FF12AB</TitleId><StoreId> 9ABC </StoreId></Game>";
        assert_eq!(read(text), Some(Identity { title: 0xFF_12AB, product: "9ABC".into() }));
        assert_eq!(read("<Game><TitleId>12</TitleId></Game>"), None);
    }
}
