//! The texture buffers kept over one buffer: a program reads a view that has a format through
//! one. One is kept for the same bytes, format and use. It goes when a byte it shows goes, and
//! when no record shows it any more: the game never says that it is done with a record, it
//! writes another over it, so what the records show is looked through from time to time
//! (`Looks`).
use graphics_layer_metal::library_memory::{MadeTexture, TexelsOfABuffer};
use std::collections::BTreeMap;
use graphics_layer_metal::fast_hash::{Set as HashSet};
use std::sync::atomic::{AtomicU64, Ordering};

/// How many looks through the records have ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Looks(pub u64);

#[derive(Debug)]
struct Kept {
    texels: TexelsOfABuffer,
    made: MadeTexture,
    /// The looks that had ended when it was last given to somebody who writes it to a record.
    given: AtomicU64,
    /// The last look found no record that shows it.
    was_shown_by_none: bool,
}

/// By the byte where it begins, then the rest of what it shows.
type Place = (u64, u64, u64, bool);

fn place_of(texels: &TexelsOfABuffer) -> Place {
    (texels.byte_offset, texels.texel_count, texels.format.metal_number(), texels.written)
}

#[derive(Debug, Default)]
pub struct TypedViews {
    by_place: BTreeMap<Place, Kept>,
    /// No view kept shows more bytes than this: how far before a byte a view can begin.
    most_bytes_of_one: u64,
}

impl TypedViews {
    pub fn count(&self) -> usize {
        self.by_place.len()
    }

    /// The one kept for `texels`, given now. Many threads ask at the same time.
    pub fn give(&self, texels: &TexelsOfABuffer, now: Looks) -> Option<MadeTexture> {
        let kept = self.by_place.get(&place_of(texels))?;
        // Written only when it is another: the line stays shared between the threads.
        if kept.given.load(Ordering::Relaxed) != now.0 {
            kept.given.store(now.0, Ordering::Relaxed);
        }
        Some(kept.made)
    }

    /// Takes those out that neither this look, of number `now`, nor the one before found in
    /// a record (`shown`: the ids the records show), and that were given to nobody since. Two
    /// looks, because a view is given a moment before it stands in its record, and a record
    /// may be copied from a place not yet looked at to one that was.
    pub fn take_those_shown_by_none(&mut self, shown: &HashSet<u64>, now: Looks) -> Vec<MadeTexture> {
        let mut gone = Vec::new();
        self.by_place.retain(|_, kept| {
            let is_shown = *kept.given.get_mut() == now.0 || shown.contains(&kept.made.resource_id);
            let goes = !is_shown && kept.was_shown_by_none;
            kept.was_shown_by_none = !is_shown;
            if goes {
                gone.push(kept.made);
            }
            !goes
        });
        gone
    }

    /// Kept from now on, and given now.
    pub fn keep(&mut self, texels: TexelsOfABuffer, made: MadeTexture, now: Looks) {
        self.most_bytes_of_one = self.most_bytes_of_one.max(texels.byte_count());
        let kept = Kept {
            texels,
            made,
            given: AtomicU64::new(now.0),
            was_shown_by_none: false,
        };
        self.by_place.insert(place_of(&texels), kept);
    }

    /// The views that show a byte of the buffer's `byte_count` bytes from `offset`: kept no
    /// longer.
    pub fn take_those_showing(&mut self, offset: u64, byte_count: u64) -> Vec<MadeTexture> {
        let end = offset.saturating_add(byte_count);
        let earliest = (offset.saturating_sub(self.most_bytes_of_one), 0, 0, false);
        let showing: Vec<Place> = self
            .by_place
            .range(earliest..(end, 0, 0, false))
            .filter(|(_, kept)| kept.texels.byte_offset.saturating_add(kept.texels.byte_count()) > offset)
            .map(|(place, _)| *place)
            .collect();
        showing
            .iter()
            .filter_map(|place| self.by_place.remove(place))
            .map(|kept| kept.made)
            .collect()
    }

    pub fn take_all(&mut self) -> Vec<MadeTexture> {
        std::mem::take(&mut self.by_place).into_values().map(|kept| kept.made).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use graphics_layer_metal::pixel_format::ColourPixelFormat;
    use graphics_layer_metal::render_pass::TextureHandle;

    fn words(byte_offset: u64, texel_count: u64) -> TexelsOfABuffer {
        TexelsOfABuffer {
            byte_offset,
            texel_count,
            format: ColourPixelFormat::R32Uint,
            written: false,
        }
    }

    fn made(number: u64) -> MadeTexture {
        MadeTexture {
            texture: TextureHandle(number),
            resource_id: number,
        }
    }

    #[test]
    fn one_view_is_kept_for_the_same_bytes_format_and_use() {
        let mut views = TypedViews::default();
        views.keep(words(64, 4), made(1), Looks(0));
        assert_eq!(views.give(&words(64, 4), Looks(0)), Some(made(1)));
        assert_eq!(views.give(&words(64, 5), Looks(0)), None);
        assert_eq!(
            views.give(
                &TexelsOfABuffer {
                    written: true,
                    ..words(64, 4)
                },
                Looks(0)
            ),
            None
        );
        assert_eq!(
            views.give(
                &TexelsOfABuffer {
                    format: ColourPixelFormat::R32Sint,
                    ..words(64, 4)
                },
                Looks(0)
            ),
            None
        );
    }

    #[test]
    fn a_view_goes_when_two_looks_find_it_in_no_record_and_nobody_was_given_it_since() {
        let mut views = TypedViews::default();
        for (number, offset) in [(1, 0), (2, 64), (3, 128)] {
            views.keep(words(offset, 4), made(number), Looks(0));
        }
        let shown = HashSet::from_iter([1]);
        assert_eq!(
            views.take_those_shown_by_none(&shown, Looks(0)),
            [],
            "all were given since the last look"
        );
        assert_eq!(views.take_those_shown_by_none(&shown, Looks(1)), [], "one look is not enough");
        assert_eq!(views.give(&words(64, 4), Looks(2)), Some(made(2)));
        assert_eq!(views.take_those_shown_by_none(&shown, Looks(2)), [made(3)]);
        assert_eq!(views.take_those_shown_by_none(&shown, Looks(3)), [], "the second begins anew");
        assert_eq!(views.take_those_shown_by_none(&shown, Looks(4)), [made(2)]);
        assert_eq!(views.count(), 1);
    }

    #[test]
    fn a_view_goes_when_a_byte_it_shows_goes_and_no_other() {
        let mut views = TypedViews::default();
        views.keep(words(0, 16), made(1), Looks(0));
        views.keep(words(60, 2), made(2), Looks(0));
        views.keep(words(64, 4), made(3), Looks(0));
        views.keep(words(80, 1), made(4), Looks(0));
        // Bytes 64 to 79 go: the first ends at 64, the second reaches into them.
        assert_eq!(views.take_those_showing(64, 16), [made(2), made(3)]);
        assert_eq!(views.count(), 2);
        assert_eq!(views.take_those_showing(64, 16), []);
        assert_eq!(views.take_all().len(), 2);
        assert_eq!(views.count(), 0);
    }
}
