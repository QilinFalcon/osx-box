//! What a context has bound for its compute program, read from the context where the game keeps
//! it: per table bank the table that was made, the root buffers the program reads and writes,
//! and its constants. Each belongs to one parameter of the program.
//!
//! The places come from the game's compute flush, which sends exactly these to its list. Its
//! loop over the table banks counts from a start that is not zero, so the code holds those
//! places less that start; `ArgumentPlaces::from_fields` undoes that, and checks it where the
//! code also holds a place without the counter.

/// A table is named by one 64-bit word, and so is a root buffer.
const TABLE_BYTE_COUNT: i64 = size_of::<u64>() as i64;
/// More banks than this and the fields were not read right.
const MOST_BANKS: i64 = 16;

/// A run of parameters of one sort: where a program says which is the first and how many
/// there are (one byte each), and where a context keeps their values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParameterRun {
    pub(crate) first_parameter_in_program: usize,
    pub(crate) count_in_program: usize,
    pub(crate) values_in_context: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArgumentPlaces {
    pub(crate) bank_count: usize,
    /// One byte per bank: the parameter its table belongs to.
    pub(crate) table_parameters_in_program: usize,
    /// The byte that says a bank has no table.
    pub(crate) no_table_parameter: u8,
    /// One table per bank, as the game made it last.
    pub(crate) made_tables_in_context: usize,
    pub(crate) read_buffers: ParameterRun,
    pub(crate) written_buffers: ParameterRun,
    pub(crate) constants: ParameterRun,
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
    /// The place the code holds without the loop's counter is not the one worked out with it.
    BiasedPlaceDisagrees {
        field: &'static str,
        direct: i64,
        through_the_counter: i64,
    },
}

impl ArgumentPlaces {
    /// `value_of` gives the value of a field by its name, or nothing when discovery could not
    /// read it for sure.
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let known = |field| value_of(field).ok_or(PlacesError::FieldNotKnown { field });
        let place = |field, value: i64| usize::try_from(value).map_err(|_| PlacesError::FieldOutOfRange { field, value });
        let known_place = |field| place(field, known(field)?);
        let run = |first, count, values| -> Result<ParameterRun, PlacesError> {
            Ok(ParameterRun {
                first_parameter_in_program: known_place(first)?,
                count_in_program: known_place(count)?,
                values_in_context: known_place(values)?,
            })
        };

        let counter_start = known("flush_bank_counter_start")?;
        let bank_count = known("flush_bank_counter_end")? - counter_start;
        if !(1..=MOST_BANKS).contains(&bank_count) {
            return Err(PlacesError::FieldOutOfRange {
                field: "flush_bank_counter_end",
                value: bank_count,
            });
        }
        let table_parameters = counter_start + known("flush_table_parameters_biased")?;
        if let Some(direct) = value_of("program_table_parameters")
            && direct != table_parameters
        {
            return Err(PlacesError::BiasedPlaceDisagrees {
                field: "program_table_parameters",
                direct,
                through_the_counter: table_parameters,
            });
        }
        let no_table_parameter = known("flush_table_parameter_none")?;
        Ok(Self {
            bank_count: bank_count as usize,
            table_parameters_in_program: place("flush_table_parameters_biased", table_parameters)?,
            no_table_parameter: u8::try_from(no_table_parameter).map_err(|_| PlacesError::FieldOutOfRange {
                field: "flush_table_parameter_none",
                value: no_table_parameter,
            })?,
            made_tables_in_context: place("flush_bank_counter_start", counter_start * TABLE_BYTE_COUNT)?,
            read_buffers: run("program_read_buffer_first", "program_read_buffer_count", "read_buffers")?,
            written_buffers: run("program_written_buffer_first", "program_written_buffer_count", "written_buffers")?,
            constants: run("program_constant_first", "program_constant_count", "constants")?,
        })
    }

    /// Everything that lies in a program, and the count of banks: the same for every kind of context.
    pub fn places_in_a_program(&self) -> impl PartialEq + std::fmt::Debug + use<> {
        let of_run = |run: &ParameterRun| (run.first_parameter_in_program, run.count_in_program);
        (
            self.bank_count,
            self.table_parameters_in_program,
            self.no_table_parameter,
            [&self.read_buffers, &self.written_buffers, &self.constants].map(of_run),
        )
    }
}

pub use crate::pass::bound::Parameter;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoundArgument {
    /// A table of views, by the word the game names it with.
    Table(u64),
    /// A root buffer, by its address as the game's GPU sees it.
    Buffer(u64),
    Constants(Vec<u32>),
}

/// Everything bound for `program` in `context`, in the order the game's flush sends it.
///
/// # Safety
/// `context` must be a live context of the game and `program` the program bound in it, both laid
/// out as `places` says, read on the thread that records into the context.
pub unsafe fn read_bound_arguments(places: &ArgumentPlaces, context: usize, program: usize) -> Vec<(Parameter, BoundArgument)> {
    // SAFETY: a word place inside the caller's live context.
    let made_by_the_game =
        |bank: usize| unsafe { ((context + places.made_tables_in_context + bank * size_of::<u64>()) as *const u64).read_unaligned() };
    // SAFETY: passed on from the caller.
    unsafe { read_bound_arguments_with_tables(places, context, program, made_by_the_game) }
}

/// As `read_bound_arguments`, with the table of each bank given by the caller, who made it from
/// what the context has bound (`table_sources`), in place of the one the game's flush made last.
///
/// # Safety
/// As `read_bound_arguments`.
pub unsafe fn read_bound_arguments_with_tables(
    places: &ArgumentPlaces,
    context: usize,
    program: usize,
    mut table_of_bank: impl FnMut(usize) -> u64,
) -> Vec<(Parameter, BoundArgument)> {
    // SAFETY (all reads below): places inside the caller's live context and program.
    let program_byte = |place: usize| unsafe { ((program + place) as *const u8).read() };
    let context_word = |place: usize| unsafe { ((context + place) as *const u64).read_unaligned() };
    let mut bound = Vec::new();
    for bank in 0..places.bank_count {
        let parameter = program_byte(places.table_parameters_in_program + bank);
        if parameter != places.no_table_parameter {
            bound.push((Parameter(parameter), BoundArgument::Table(table_of_bank(bank))));
        }
    }
    for run in [&places.read_buffers, &places.written_buffers] {
        let first = program_byte(run.first_parameter_in_program);
        for index in 0..program_byte(run.count_in_program) {
            let address = context_word(run.values_in_context + usize::from(index) * size_of::<u64>());
            bound.push((Parameter(first.wrapping_add(index)), BoundArgument::Buffer(address)));
        }
    }
    let constant_count = usize::from(program_byte(places.constants.count_in_program));
    if constant_count != 0 {
        let first_word = (context + places.constants.values_in_context) as *const u32;
        // SAFETY: the context keeps as many constants as any program takes.
        let words = (0..constant_count).map(|index| unsafe { first_word.add(index).read_unaligned() });
        let parameter = Parameter(program_byte(places.constants.first_parameter_in_program));
        bound.push((parameter, BoundArgument::Constants(words.collect())));
    }
    bound
}

/// Where a program keeps the layout of each bank's table, and a context a table that other
/// code prepared for a bank. From discovery (the game's compute flush, whose loop over the
/// banks counts from a start that is not zero: see the head of this file).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableSourcePlaces {
    table_layouts_in_program: usize,
    prepared_tables_in_context: usize,
}

impl TableSourcePlaces {
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let known = |field| value_of(field).ok_or(PlacesError::FieldNotKnown { field });
        let counter_start = known("flush_bank_counter_start")?;
        let through_the_counter = |field| -> Result<usize, PlacesError> {
            let value = known(field)? + counter_start * TABLE_BYTE_COUNT;
            usize::try_from(value).map_err(|_| PlacesError::FieldOutOfRange { field, value })
        };
        Ok(Self {
            table_layouts_in_program: through_the_counter("flush_table_layouts_biased")?,
            prepared_tables_in_context: through_the_counter("flush_prepared_tables_biased")?,
        })
    }
}

/// Where the table of a bank comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableSource {
    /// Other code of the game prepared one for the bank: the word it is named with.
    Prepared(u64),
    /// It is made from this layout of the program and what the context has bound in its slots.
    OfLayout(usize),
}

/// The layout `program` has for the table of `bank`. It is the program's whatever a context
/// holds, so also where other code prepared the table: the program reads a prepared table
/// at the places its own layout says. (Read in the one build: the game's flush takes this
/// word for every bank the program has a table parameter for, before it looks whether a
/// table was prepared.)
///
/// # Safety
/// `program` must be a live program of the game that takes a table for `bank`.
pub unsafe fn layout_of_bank(sources: &TableSourcePlaces, program: usize, bank: usize) -> usize {
    // SAFETY: a word inside the caller's live program.
    unsafe { ((program + sources.table_layouts_in_program + bank * size_of::<u64>()) as *const u64).read_unaligned() as usize }
}

/// The source of the table of every bank `program` takes a table for, by bank.
///
/// # Safety
/// As `read_bound_arguments`.
pub unsafe fn table_sources(
    places: &ArgumentPlaces,
    sources: &TableSourcePlaces,
    context: usize,
    program: usize,
) -> Vec<(usize, TableSource)> {
    // SAFETY (all reads below): places inside the caller's live context and program.
    let program_byte = |place: usize| unsafe { ((program + place) as *const u8).read() };
    let program_word = |place: usize| unsafe { ((program + place) as *const u64).read_unaligned() };
    let context_word = |place: usize| unsafe { ((context + place) as *const u64).read_unaligned() };
    (0..places.bank_count)
        .filter(|bank| program_byte(places.table_parameters_in_program + bank) != places.no_table_parameter)
        .map(|bank| {
            let word_of_bank = bank * size_of::<u64>();
            let source = match context_word(sources.prepared_tables_in_context + word_of_bank) {
                0 => TableSource::OfLayout(program_word(sources.table_layouts_in_program + word_of_bank) as usize),
                prepared => TableSource::Prepared(prepared),
            };
            (bank, source)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const COUNTER_START: i64 = 0x100;
    const BANK_COUNT: i64 = 4;
    const TABLE_PARAMETERS: i64 = 0x20;

    fn field(name: &str) -> Option<i64> {
        Some(match name {
            "flush_bank_counter_start" => COUNTER_START,
            "flush_bank_counter_end" => COUNTER_START + BANK_COUNT,
            "flush_table_parameters_biased" => TABLE_PARAMETERS - COUNTER_START,
            "program_table_parameters" => TABLE_PARAMETERS,
            "flush_table_parameter_none" => 0xff,
            "program_read_buffer_first" => 0x28,
            "program_read_buffer_count" => 0x29,
            "read_buffers" => 0x10,
            "program_written_buffer_first" => 0x2a,
            "program_written_buffer_count" => 0x2b,
            "written_buffers" => 0x20,
            "program_constant_first" => 0x2c,
            "program_constant_count" => 0x2d,
            "constants" => 0x30,
            _ => return None,
        })
    }

    /// A context as long as the made tables of `field` need, and a program beside it.
    struct Game {
        context: Vec<u64>,
        program: [u8; 0x30],
    }

    fn game() -> Game {
        let mut context = vec![0u64; (COUNTER_START + BANK_COUNT) as usize];
        context[2] = 0xaaaa; // read buffer 0
        context[3] = 0xbbbb; // read buffer 1
        context[4] = 0xcccc; // written buffer 0
        context[6] = 0x0000_0002_0000_0001; // constants 1, 2
        context[7] = 0x0000_0004_0000_0003; // constants 3, (4)
        context[COUNTER_START as usize] = 0x1000;
        context[COUNTER_START as usize + 2] = 0x3000;
        let mut program = [0u8; 0x30];
        program[0x20..0x24].copy_from_slice(&[5, 0xff, 6, 0xff]);
        program[0x28..0x2e].copy_from_slice(&[1, 2, 3, 1, 0, 3]);
        Game { context, program }
    }

    fn read(game: &Game) -> Vec<(Parameter, BoundArgument)> {
        let places = ArgumentPlaces::from_fields(field).unwrap();
        // SAFETY: both blocks live here and are as long as the places need.
        unsafe { read_bound_arguments(&places, game.context.as_ptr() as usize, game.program.as_ptr() as usize) }
    }

    #[test]
    fn every_sort_is_read_for_its_parameter_in_the_order_of_the_flush() {
        assert_eq!(
            read(&game()),
            vec![
                (Parameter(5), BoundArgument::Table(0x1000)),
                (Parameter(6), BoundArgument::Table(0x3000)),
                (Parameter(1), BoundArgument::Buffer(0xaaaa)),
                (Parameter(2), BoundArgument::Buffer(0xbbbb)),
                (Parameter(3), BoundArgument::Buffer(0xcccc)),
                (Parameter(0), BoundArgument::Constants(vec![1, 2, 3])),
            ]
        );
    }

    #[test]
    fn a_place_the_code_also_holds_directly_must_agree() {
        let moved = |name: &'static str| {
            if name == "program_table_parameters" {
                Some(TABLE_PARAMETERS + 1)
            } else {
                field(name)
            }
        };
        assert_eq!(
            ArgumentPlaces::from_fields(moved),
            Err(PlacesError::BiasedPlaceDisagrees {
                field: "program_table_parameters",
                direct: TABLE_PARAMETERS + 1,
                through_the_counter: TABLE_PARAMETERS
            })
        );
        let without = |name: &'static str| if name == "program_table_parameters" { None } else { field(name) };
        assert!(ArgumentPlaces::from_fields(without).is_ok());
    }

    #[test]
    fn a_bank_count_that_cannot_be_is_refused() {
        let no_banks = |name: &'static str| {
            if name == "flush_bank_counter_end" {
                Some(COUNTER_START)
            } else {
                field(name)
            }
        };
        assert!(matches!(
            ArgumentPlaces::from_fields(no_banks),
            Err(PlacesError::FieldOutOfRange { .. })
        ));
    }
}
