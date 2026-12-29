//! What a dispatch of sga will run, read from the context before the game's code runs, and
//! judged against what the host saw arrive on the same thread during that call.
//!
//! The pipeline is named by the object the game's program holds for it. The layer never looks
//! inside that object; the host knows its own pipeline by the same address.
pub use crate::pass::bound::{CountsRecord, DispatchCounts, PipelineObject, ThreadgroupCounts};

/// Where a context keeps its bound program and a program its compute pipeline. From discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProgramPlaces {
    bound_program_in_context: usize,
    compute_pipeline_in_program: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlacesError {
    FieldNotKnown { field: &'static str },
    FieldOutOfRange { field: &'static str, value: i64 },
}

impl ProgramPlaces {
    /// `value_of` gives the value of a field by its name, or nothing when discovery could not
    /// read it for sure.
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let offset = |field| -> Result<usize, PlacesError> {
            let value = value_of(field).ok_or(PlacesError::FieldNotKnown { field })?;
            usize::try_from(value).map_err(|_| PlacesError::FieldOutOfRange { field, value })
        };
        Ok(Self {
            bound_program_in_context: offset("bound_program")?,
            compute_pipeline_in_program: offset("program_compute_pipeline")?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PredictedDispatch {
    pub pipeline: PipelineObject,
    pub counts: DispatchCounts,
}

/// What the dispatch of `context` with these counts will run. Nothing when no program is bound.
///
/// # Safety
/// `context` must be a live context of the game whose layout `places` describes, read on the
/// thread that records into it.
pub unsafe fn predict(places: &ProgramPlaces, context: usize, counts: DispatchCounts) -> Option<PredictedDispatch> {
    // SAFETY: a pointer field of the caller's live context.
    let program = unsafe { ((context + places.bound_program_in_context) as *const usize).read() };
    if program == 0 {
        return None;
    }
    // SAFETY: the context's bound program stays alive while it is bound.
    let pipeline = unsafe { ((program + places.compute_pipeline_in_program) as *const usize).read() };
    Some(PredictedDispatch {
        pipeline: PipelineObject(pipeline),
        counts,
    })
}

/// The program bound in `context`, or zero.
///
/// # Safety
/// As `predict`.
pub unsafe fn bound_program(places: &ProgramPlaces, context: usize) -> usize {
    // SAFETY: a pointer field of the caller's live context.
    unsafe { ((context + places.bound_program_in_context) as *const usize).read() }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACES: ProgramPlaces = ProgramPlaces {
        bound_program_in_context: 8,
        compute_pipeline_in_program: 16,
    };
    const COUNTS: DispatchCounts = DispatchCounts::Given([4, 2, 1]);
    const PIPELINE: PipelineObject = PipelineObject(0x5000);

    fn predicted() -> Option<PredictedDispatch> {
        Some(PredictedDispatch {
            pipeline: PIPELINE,
            counts: COUNTS,
        })
    }

    #[test]
    fn the_pipeline_is_read_through_the_bound_program() {
        let program: [usize; 3] = [0, 0, PIPELINE.0];
        let context: [usize; 2] = [0, program.as_ptr() as usize];
        // SAFETY: both blocks live here and are as long as the places need.
        let prediction = unsafe { predict(&PLACES, context.as_ptr() as usize, COUNTS) };
        assert_eq!(prediction, predicted());
    }

    #[test]
    fn nothing_is_predicted_without_a_bound_program() {
        let context: [usize; 2] = [0, 0];
        // SAFETY: the block lives here; no program is read.
        let prediction = unsafe { predict(&PLACES, context.as_ptr() as usize, COUNTS) };
        assert_eq!(prediction, None);
    }

    #[test]
    fn a_missing_field_is_named() {
        let places = ProgramPlaces::from_fields(|field| (field == "bound_program").then_some(8));
        assert_eq!(
            places,
            Err(PlacesError::FieldNotKnown {
                field: "program_compute_pipeline"
            })
        );
    }
}
