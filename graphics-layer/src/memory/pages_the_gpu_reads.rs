//! The pages of the game's memory that are pages of a texture too (`textures_over_pages`), from
//! the moment they become that until no list can read them there any more. The game gives such
//! memory up by its own count of frames and knows nothing of our lists, so whoever puts other
//! bytes there asks here first.
//!
//! A page is known by where its section is in this process (`how_bytes_lie`).
use graphics_layer_metal::fast_hash::{Map as HashMap};
use std::ops::Range;

pub const PAGE_BYTE_COUNT: u64 = 16 << 10;

#[derive(Debug, Default)]
pub struct PagesTheGpuReads {
    /// How many textures have the page: one leaves it while the next has come already.
    textures_on: HashMap<u64, u32>,
}

fn pages(places: &Range<u64>) -> Range<u64> {
    places.start / PAGE_BYTE_COUNT..places.end.div_ceil(PAGE_BYTE_COUNT)
}

impl PagesTheGpuReads {
    pub fn are_read(&mut self, places: &[Range<u64>]) {
        for page in places.iter().flat_map(pages) {
            *self.textures_on.entry(page).or_default() += 1;
        }
    }

    /// Once for each time they were said to be.
    pub fn are_read_no_more(&mut self, places: &[Range<u64>]) {
        for page in places.iter().flat_map(pages) {
            if let Some(count) = self.textures_on.get_mut(&page) {
                *count -= 1;
                if *count == 0 {
                    self.textures_on.remove(&page);
                }
            }
        }
    }

    pub fn has_any_of(&self, places: &Range<u64>) -> bool {
        pages(places).any(|page| self.textures_on.contains_key(&page))
    }

    pub fn count(&self) -> u64 {
        self.textures_on.len() as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_read_until_the_last_texture_on_it_is_gone() {
        const PAGE: u64 = PAGE_BYTE_COUNT;
        let mut pages = PagesTheGpuReads::default();
        pages.are_read(&[PAGE..3 * PAGE, 8 * PAGE..9 * PAGE]);
        pages.are_read(&[2 * PAGE..3 * PAGE]);
        assert!(pages.has_any_of(&(3 * PAGE - 1..5 * PAGE)) && !pages.has_any_of(&(3 * PAGE..8 * PAGE)));
        pages.are_read_no_more(&[PAGE..3 * PAGE, 8 * PAGE..9 * PAGE]);
        assert_eq!((pages.count(), pages.has_any_of(&(0..2 * PAGE)), pages.has_any_of(&(2 * PAGE..2 * PAGE + 1))), (1, false, true));
        pages.are_read_no_more(&[2 * PAGE..3 * PAGE]);
        assert_eq!(pages.count(), 0);
    }
}
