//! The key a context's state gives for a pipeline when the context was given no pipeline
//! object: the game's flush of a draw's state makes it on its stack and asks a function of the
//! game (`pipeline_by_key`) for the object of that key. Made here whole from what the context
//! was told, so that a draw of such a context can be the layer's.
//!
//! Every place comes from discovery (the flush's own copies). Three things cannot be read off
//! a single operand and are held to here, each checked against the code when the places are
//! made, so that another build of the game fails loudly and is not read wrongly:
//! the two halves of the key's first words change places; a part is as long as the gap to the
//! next part of the key, the last part one byte; and the class of a primitive is made by the
//! comparisons of `PrimitiveClassRule`.

/// The order word of the instruction that copies the first words: its two halves change places.
const HALVES_CHANGE_PLACES: i64 = 0x4e;
/// The last part of the key is one byte, and the key ends with it.
const LAST_PART_BYTE_COUNT: usize = 1;

/// How the game makes the class of a primitive for the key, with the constants its code has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PrimitiveClassRule {
    first: u8,
    class_of_the_first: u8,
    pair_mask: u8,
    pair: u8,
    class_of_the_pair: u8,
    one: u8,
    class_of_the_one: u8,
    limit: u8,
    class_below_the_limit: u8,
    class_from_the_limit: u8,
}

impl PrimitiveClassRule {
    fn class_of(&self, primitive: u8) -> u8 {
        if primitive == self.first {
            self.class_of_the_first
        } else if primitive & self.pair_mask == self.pair {
            self.class_of_the_pair
        } else if primitive == self.one {
            self.class_of_the_one
        } else if primitive < self.limit {
            self.class_below_the_limit
        } else {
            self.class_from_the_limit
        }
    }
}

/// Bytes of the context copied into the key as they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CopiedPart {
    in_context: usize,
    in_key: usize,
    byte_count: usize,
}

/// Where the context keeps what the key is made of, and where each part stands in the key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PipelineKeyPlaces {
    /// The first words: two halves of this many bytes each, which change places in the key.
    first_words_in_context: usize,
    half_byte_count: usize,
    copied: [CopiedPart; 4],
    masked_byte_in_context: usize,
    masked_byte_mask: u8,
    masked_byte_in_key: usize,
    primitive_in_context: usize,
    primitive_class: PrimitiveClassRule,
    primitive_class_in_key: usize,
    waits_in_context: usize,
    key_byte_count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlacesError {
    FieldNotKnown {
        field: &'static str,
    },
    FieldOutOfRange {
        field: &'static str,
        value: i64,
    },
    /// The code no longer does what the rule written down here says.
    RuleNotAsWrittenDown {
        rule: &'static str,
    },
}

impl PipelineKeyPlaces {
    /// `value_of` gives the value of a field by its name, or nothing when discovery could not
    /// read it for sure.
    pub fn from_fields(value_of: impl Fn(&str) -> Option<i64>) -> Result<Self, PlacesError> {
        let known = |field: &'static str| value_of(field).ok_or(PlacesError::FieldNotKnown { field });
        let place = |field: &'static str| -> Result<usize, PlacesError> {
            let value = known(field)?;
            usize::try_from(value).map_err(|_| PlacesError::FieldOutOfRange { field, value })
        };
        let byte = |field: &'static str| -> Result<u8, PlacesError> {
            let value = known(field)?;
            u8::try_from(value).map_err(|_| PlacesError::FieldOutOfRange { field, value })
        };
        // The flush places the first parts from its stack pointer and the last from the key's start.
        let key_on_stack = place("draw_key_on_stack")?;
        let from_the_stack = |field: &'static str| -> Result<usize, PlacesError> {
            let on_stack = place(field)?;
            on_stack.checked_sub(key_on_stack).ok_or(PlacesError::FieldOutOfRange {
                field,
                value: on_stack as i64,
            })
        };
        let not_as_written = |rule| PlacesError::RuleNotAsWrittenDown { rule };
        if known("draw_key_first_words_order")? != HALVES_CHANGE_PLACES {
            return Err(not_as_written("the two halves of the key's first words change places"));
        }
        let blend_state_in_key = from_the_stack("draw_key_blend_state_on_stack")?;
        let depth_state_in_key = from_the_stack("draw_key_depth_state_on_stack")?;
        let raster_state_in_key = from_the_stack("draw_key_raster_state_on_stack")?;
        let masked_byte_in_key = from_the_stack("draw_key_masked_byte_on_stack")?;
        let primitive_class_in_key = place("draw_key_primitive_class_in_key")?;
        let first_formats_in_key = place("draw_key_first_formats_in_key")?;
        let last_format_in_key = place("draw_key_last_format_in_key")?;
        let key_byte_count = last_format_in_key + LAST_PART_BYTE_COUNT;

        // The parts in the order they stand in the key; each is as long as the gap to the next.
        let starts = [
            0,
            blend_state_in_key,
            depth_state_in_key,
            raster_state_in_key,
            masked_byte_in_key,
            primitive_class_in_key,
            first_formats_in_key,
            last_format_in_key,
            key_byte_count,
        ];
        if !starts.is_sorted_by(|before, after| before < after) {
            return Err(not_as_written("the parts of the key stand in the order the flush writes them"));
        }
        let byte_count_from = |start: usize| starts[starts.iter().position(|at| *at == start).expect("one of the starts") + 1] - start;
        if byte_count_from(masked_byte_in_key) != 1 || byte_count_from(primitive_class_in_key) != 1 {
            return Err(not_as_written("the masked byte and the class of the primitive are one byte each"));
        }
        let first_words_byte_count = byte_count_from(0);
        if first_words_byte_count % 2 != 0 {
            return Err(not_as_written("the key's first words are two halves"));
        }
        // The last format is copied on its own; it follows the first ones in the context as in the key.
        if place("draw_key_last_format_in_context")? != last_format_in_key - first_formats_in_key {
            return Err(not_as_written(
                "the last format follows the first ones in the context as in the key",
            ));
        }
        let copied = |in_context: usize, in_key: usize| CopiedPart {
            in_context,
            in_key,
            byte_count: byte_count_from(in_key),
        };
        Ok(Self {
            first_words_in_context: place("draw_key_first_words")?,
            half_byte_count: first_words_byte_count / 2,
            copied: [
                copied(place("draw_key_blend_state")?, blend_state_in_key),
                copied(place("draw_key_depth_state")?, depth_state_in_key),
                copied(place("draw_key_raster_state")?, raster_state_in_key),
                CopiedPart {
                    in_context: place("draw_key_target_formats")?,
                    in_key: first_formats_in_key,
                    byte_count: key_byte_count - first_formats_in_key,
                },
            ],
            masked_byte_in_context: place("draw_key_masked_byte")?,
            masked_byte_mask: byte("draw_key_masked_byte_mask")?,
            masked_byte_in_key,
            primitive_in_context: place("draw_key_primitive")?,
            primitive_class: PrimitiveClassRule {
                first: byte("draw_key_primitive_first")?,
                class_of_the_first: byte("draw_key_primitive_class_of_the_first")?,
                pair_mask: byte("draw_key_primitive_pair_mask")?,
                pair: byte("draw_key_primitive_pair")?,
                class_of_the_pair: byte("draw_key_primitive_class_of_the_pair")?,
                one: byte("draw_key_primitive_one")?,
                class_of_the_one: byte("draw_key_primitive_class_of_the_one")?,
                limit: byte("draw_key_primitive_limit")?,
                class_below_the_limit: byte("draw_key_primitive_class_below_the_limit")?,
                class_from_the_limit: byte("draw_key_primitive_class_from_the_limit")?,
            },
            primitive_class_in_key,
            waits_in_context: place("draw_key_waits")?,
            key_byte_count,
        })
    }

    pub fn key_byte_count(&self) -> usize {
        self.key_byte_count
    }
}

/// The key of what `context` has bound, into `key` (emptied first), and the byte the game's
/// flush passes with it: whether the draw waits for a pipeline that is not ready.
///
/// # Safety
/// `context` must be a live graphics context of the game whose layout `places` describes,
/// read on the thread that records into it.
pub unsafe fn pipeline_key_into(places: &PipelineKeyPlaces, context: usize, key: &mut Vec<u8>) -> u8 {
    key.clear();
    key.resize(places.key_byte_count, 0);
    // SAFETY (all reads below): places inside the caller's live context.
    let bytes_of =
        |in_context: usize, byte_count: usize| unsafe { std::slice::from_raw_parts((context + in_context) as *const u8, byte_count) };
    let half = places.half_byte_count;
    key[..half].copy_from_slice(bytes_of(places.first_words_in_context + half, half));
    key[half..2 * half].copy_from_slice(bytes_of(places.first_words_in_context, half));
    for part in &places.copied {
        key[part.in_key..part.in_key + part.byte_count].copy_from_slice(bytes_of(part.in_context, part.byte_count));
    }
    key[places.masked_byte_in_key] = bytes_of(places.masked_byte_in_context, 1)[0] & places.masked_byte_mask;
    key[places.primitive_class_in_key] = places.primitive_class.class_of(bytes_of(places.primitive_in_context, 1)[0]);
    bytes_of(places.waits_in_context, 1)[0]
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIRST_WORDS: usize = 0x20;
    const FORMATS: usize = 0x90;
    const BLEND: usize = 0x58;
    const DEPTH: usize = 0x4e;
    const RASTER: usize = 0x4c;
    const MASKED: usize = 0x5a;
    const PRIMITIVE: usize = 0x5d;
    const WAITS: usize = 0xc2;
    const KEY_ON_STACK: i64 = 0x110;

    /// The fields as a made-up flush would give them; `changed` replaces one.
    fn fields(changed: Option<(&'static str, i64)>) -> impl Fn(&str) -> Option<i64> {
        move |name: &str| {
            if let Some((field, value)) = changed
                && field == name
            {
                return Some(value);
            }
            Some(match name {
                "draw_key_first_words" => FIRST_WORDS as i64,
                "draw_key_first_words_order" => HALVES_CHANGE_PLACES,
                "draw_key_target_formats" => FORMATS as i64,
                "draw_key_on_stack" => KEY_ON_STACK,
                "draw_key_blend_state" => BLEND as i64,
                "draw_key_blend_state_on_stack" => KEY_ON_STACK + 0x10,
                "draw_key_depth_state" => DEPTH as i64,
                "draw_key_depth_state_on_stack" => KEY_ON_STACK + 0x12,
                "draw_key_raster_state" => RASTER as i64,
                "draw_key_raster_state_on_stack" => KEY_ON_STACK + 0x14,
                "draw_key_masked_byte" => MASKED as i64,
                "draw_key_masked_byte_mask" => 0x7f,
                "draw_key_masked_byte_on_stack" => KEY_ON_STACK + 0x15,
                "draw_key_primitive" => PRIMITIVE as i64,
                "draw_key_primitive_class_in_key" => 0x16,
                "draw_key_first_formats_in_key" => 0x17,
                "draw_key_last_format_in_context" => 8,
                "draw_key_last_format_in_key" => 0x1f,
                "draw_key_waits" => WAITS as i64,
                "draw_key_primitive_first" => 1,
                "draw_key_primitive_class_of_the_first" => 1,
                "draw_key_primitive_pair_mask" => 0xfe,
                "draw_key_primitive_pair" => 2,
                "draw_key_primitive_class_of_the_pair" => 2,
                "draw_key_primitive_one" => 0x11,
                "draw_key_primitive_class_of_the_one" => 0x11,
                "draw_key_primitive_limit" => 0x20,
                "draw_key_primitive_class_below_the_limit" => 4,
                "draw_key_primitive_class_from_the_limit" => 0x20,
                _ => return None,
            })
        }
    }

    /// A made-up context whose byte at `place` is `place` itself, so every byte of a key says
    /// where it came from.
    fn context() -> Vec<u8> {
        (0..=u8::MAX).collect()
    }

    fn key_of(context: &[u8]) -> (Vec<u8>, u8) {
        let places = PipelineKeyPlaces::from_fields(fields(None)).unwrap();
        let mut key = vec![0xee; 3];
        // SAFETY: a context of the test, as large as the places reach.
        let waits = unsafe { pipeline_key_into(&places, context.as_ptr() as usize, &mut key) };
        (key, waits)
    }

    #[test]
    fn every_part_of_the_key_comes_from_its_place() {
        let mut context = context();
        context[PRIMITIVE] = 0x30;
        context[MASKED] = 0xff;
        let (key, waits) = key_of(&context);
        let range = |from: usize, byte_count: usize| (from..from + byte_count).map(|place| place as u8).collect::<Vec<_>>();
        assert_eq!(key.len(), 0x20);
        assert_eq!(key[0..8], range(FIRST_WORDS + 8, 8), "the second half comes first");
        assert_eq!(key[8..16], range(FIRST_WORDS, 8));
        assert_eq!(key[0x10..0x12], range(BLEND, 2));
        assert_eq!(key[0x12..0x14], range(DEPTH, 2));
        assert_eq!(key[0x14], RASTER as u8);
        assert_eq!(key[0x15], 0x7f, "masked");
        assert_eq!(key[0x16], 0x20, "the class, not the primitive");
        assert_eq!(key[0x17..0x20], range(FORMATS, 9));
        assert_eq!(waits, WAITS as u8);
    }

    #[test]
    fn the_class_of_a_primitive_follows_the_comparisons_of_the_code() {
        let class_of = |primitive: u8| {
            let mut context = context();
            context[PRIMITIVE] = primitive;
            key_of(&context).0[0x16]
        };
        assert_eq!(class_of(1), 1);
        assert_eq!(class_of(2), 2);
        assert_eq!(class_of(3), 2);
        assert_eq!(class_of(0x11), 0x11);
        assert_eq!(class_of(0), 4);
        assert_eq!(class_of(4), 4);
        assert_eq!(class_of(0x1f), 4);
        assert_eq!(class_of(0x20), 0x20);
        assert_eq!(class_of(0xff), 0x20);
    }

    #[test]
    fn a_constant_of_the_class_rule_is_taken_from_the_code() {
        let places = PipelineKeyPlaces::from_fields(fields(Some(("draw_key_primitive_limit", 0x40)))).unwrap();
        assert_eq!(places.primitive_class.class_of(0x30), 4);
    }

    #[test]
    fn code_that_orders_the_first_words_otherwise_is_refused() {
        let places = PipelineKeyPlaces::from_fields(fields(Some(("draw_key_first_words_order", 0x1b))));
        assert!(matches!(places, Err(PlacesError::RuleNotAsWrittenDown { .. })));
    }

    #[test]
    fn parts_that_do_not_stand_in_the_written_order_are_refused() {
        let places = PipelineKeyPlaces::from_fields(fields(Some(("draw_key_depth_state_on_stack", KEY_ON_STACK + 0x30))));
        assert!(matches!(places, Err(PlacesError::RuleNotAsWrittenDown { .. })));
        let places = PipelineKeyPlaces::from_fields(fields(Some(("draw_key_last_format_in_context", 4))));
        assert!(matches!(places, Err(PlacesError::RuleNotAsWrittenDown { .. })));
        let places = PipelineKeyPlaces::from_fields(fields(Some(("draw_key_primitive_class_in_key", 0x15))));
        assert!(matches!(places, Err(PlacesError::RuleNotAsWrittenDown { .. })));
    }

    #[test]
    fn a_field_discovery_could_not_read_is_named() {
        let without = |name: &str| if name == "draw_key_waits" { None } else { fields(None)(name) };
        assert_eq!(
            PipelineKeyPlaces::from_fields(without),
            Err(PlacesError::FieldNotKnown { field: "draw_key_waits" })
        );
    }
}
