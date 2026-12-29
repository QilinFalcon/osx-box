//! What the records of an indirect draw function name, read from the function itself.
//!
//! The game has two pairs of indirect draw functions whose code is one and the same but for
//! the command signature each hands its list: one of a pair draws vertices, the other through
//! indices. The game makes both signatures where it starts its device, each from a description
//! that says how many bytes a record of it has: 16 for vertices, 20 with indices. A function
//! draws what the signature it hands on was made for.
//!
//! Every value is a field of discovery. Nothing relies on the order of the functions or of the
//! signatures, and a build that describes its records otherwise is refused by name.

use super::draw::RecordKind;

/// A description of one argument whose records have `byte_count` bytes, as the game stores it
/// in one move: the stride in the low half, the count of arguments in the high half.
const fn one_argument_with_records_of(byte_count: i64) -> i64 {
    1 << 32 | byte_count
}

const DESCRIPTION_OF_DRAW_RECORDS: (&str, i64) = ("draw_record_description", one_argument_with_records_of(16));
const DESCRIPTION_OF_INDEXED_DRAW_RECORDS: (&str, i64) = ("indexed_draw_record_description", one_argument_with_records_of(20));
const SIGNATURE_OF_DRAW_RECORDS: &str = "draw_record_signature";
const SIGNATURE_OF_INDEXED_DRAW_RECORDS: &str = "indexed_draw_record_signature";

/// The field that holds the signature the draw function `function` hands its list.
pub fn field_of_the_signature_handed_on_by(function: &str) -> String {
    format!("record_signature_handed_on_by_{function}")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KindNotKnown {
    FieldNotKnown(String),
    /// The game describes the records of a signature otherwise than the layer reads them.
    RecordsDescribedOtherwise {
        field: &'static str,
        found: i64,
    },
    /// One object would be the signature of both kinds: nothing tells the kinds apart then.
    OneSignatureForBothKinds,
    /// The function hands on a signature that is neither of the two.
    SignatureOfNeitherKind,
}

/// What the records name that the indirect draw function `function` draws from.
pub fn record_kind_of(function: &str, field: impl Fn(&str) -> Option<i64>) -> Result<RecordKind, KindNotKnown> {
    let known = |name: &str| field(name).ok_or_else(|| KindNotKnown::FieldNotKnown(name.to_string()));
    for (name, expected) in [DESCRIPTION_OF_DRAW_RECORDS, DESCRIPTION_OF_INDEXED_DRAW_RECORDS] {
        let found = known(name)?;
        if found != expected {
            return Err(KindNotKnown::RecordsDescribedOtherwise { field: name, found });
        }
    }
    let of_draws = known(SIGNATURE_OF_DRAW_RECORDS)?;
    let of_indexed_draws = known(SIGNATURE_OF_INDEXED_DRAW_RECORDS)?;
    if of_draws == of_indexed_draws {
        return Err(KindNotKnown::OneSignatureForBothKinds);
    }
    let handed_on = known(&field_of_the_signature_handed_on_by(function))?;
    if handed_on == of_draws {
        Ok(RecordKind::Plain)
    } else if handed_on == of_indexed_draws {
        Ok(RecordKind::Indexed)
    } else {
        Err(KindNotKnown::SignatureOfNeitherKind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OF_DRAWS: i64 = 0x7000;
    const OF_INDEXED_DRAWS: i64 = 0x7008;

    /// The fields of a game whose function `first` hands on `handed_on`, with `changed`
    /// in place of what a sound game holds.
    fn fields(handed_on: i64, changed: &[(&str, Option<i64>)]) -> impl Fn(&str) -> Option<i64> {
        let changed: Vec<(String, Option<i64>)> = changed.iter().map(|(name, value)| (name.to_string(), *value)).collect();
        move |name: &str| {
            if let Some((_, value)) = changed.iter().find(|(changed, _)| changed == name) {
                return *value;
            }
            match name {
                "draw_record_description" => Some(0x1_0000_0010),
                "indexed_draw_record_description" => Some(0x1_0000_0014),
                "draw_record_signature" => Some(OF_DRAWS),
                "indexed_draw_record_signature" => Some(OF_INDEXED_DRAWS),
                "record_signature_handed_on_by_first" => Some(handed_on),
                _ => None,
            }
        }
    }

    #[test]
    fn a_function_draws_what_the_signature_it_hands_on_was_made_for() {
        assert_eq!(record_kind_of("first", fields(OF_DRAWS, &[])), Ok(RecordKind::Plain));
        assert_eq!(record_kind_of("first", fields(OF_INDEXED_DRAWS, &[])), Ok(RecordKind::Indexed));
    }

    #[test]
    fn the_order_of_the_signatures_decides_nothing() {
        let swapped = [
            ("draw_record_signature", Some(OF_INDEXED_DRAWS)),
            ("indexed_draw_record_signature", Some(OF_DRAWS)),
        ];
        assert_eq!(record_kind_of("first", fields(OF_DRAWS, &swapped)), Ok(RecordKind::Indexed));
    }

    #[test]
    fn a_build_that_describes_its_records_otherwise_is_refused_by_name() {
        let longer = [("draw_record_description", Some(0x1_0000_0014))];
        assert_eq!(
            record_kind_of("first", fields(OF_DRAWS, &longer)),
            Err(KindNotKnown::RecordsDescribedOtherwise {
                field: "draw_record_description",
                found: 0x1_0000_0014
            })
        );
        let two_arguments = [("indexed_draw_record_description", Some(0x2_0000_0014))];
        assert!(matches!(
            record_kind_of("first", fields(OF_DRAWS, &two_arguments)),
            Err(KindNotKnown::RecordsDescribedOtherwise { .. })
        ));
    }

    #[test]
    fn a_signature_of_neither_kind_or_of_both_is_no_kind() {
        assert_eq!(
            record_kind_of("first", fields(0x7010, &[])),
            Err(KindNotKnown::SignatureOfNeitherKind)
        );
        let one = [("indexed_draw_record_signature", Some(OF_DRAWS))];
        assert_eq!(
            record_kind_of("first", fields(OF_DRAWS, &one)),
            Err(KindNotKnown::OneSignatureForBothKinds)
        );
    }

    #[test]
    fn a_field_discovery_did_not_find_is_named() {
        let missing = [("draw_record_signature", None)];
        assert_eq!(
            record_kind_of("first", fields(OF_DRAWS, &missing)),
            Err(KindNotKnown::FieldNotKnown("draw_record_signature".to_string()))
        );
        assert_eq!(
            record_kind_of("second", fields(OF_DRAWS, &[])),
            Err(KindNotKnown::FieldNotKnown("record_signature_handed_on_by_second".to_string()))
        );
    }
}
