//! One recorded list that is a whole render pass: its targets first (or, for a pass without
//! targets, its area), then everything inside it. The native side opens the pass on those targets, encodes the commands and ends the pass,
//! in one crossing (`native/metal4_pass_encoder.h`).
//!
//! The commands are those of `crate::render_pass` together with the render commands of
//! `crate::list` (the arguments of each stage, mesh threadgroups by given counts). The list has
//! the framing of every list (`crate::words`) and may bring upload bytes of its own.
use crate::list::{Command, Encoder, read_command, write_command};
use crate::pass_words::{read_pass_command, write_pass_command};
use crate::render_pass::{AreaWithoutTargets, PassCommand, PassTargets, STEP_RESULTS_ALIGNMENT_BYTE_COUNT, StepKernel};
use crate::target_words::{
    KIND_BEGIN_PASS, KIND_BEGIN_PASS_WITHOUT_TARGETS, read_area_without_targets, read_targets, write_area_without_targets, write_targets, write_targets_again,
};
use crate::words::{LateWords, ListError, ListWriter, RecordedList, UploadOffset, raw_commands};

/// One command inside a pass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InPass {
    /// A render command of `crate::list`.
    Render(Command),
    Pass(PassCommand),
}

impl InPass {
    pub fn is_draw(&self) -> bool {
        match self {
            InPass::Render(command) => matches!(command, Command::DrawMeshThreadgroups { .. }),
            InPass::Pass(command) => matches!(
                command,
                PassCommand::Draw { .. }
                    | PassCommand::DrawIndexed { .. }
                    | PassCommand::DrawOfAStep { .. }
                    | PassCommand::DrawMeshThreadgroupsOfAStep { .. }
            ),
        }
    }
}

/// A pass list read back.
#[derive(Clone, Debug, PartialEq)]
pub struct PassList {
    /// No colour and no depth for a pass without targets.
    pub targets: PassTargets,
    /// The area of a pass without targets, and only of such a pass.
    pub area_without_targets: Option<AreaWithoutTargets>,
    pub commands: Vec<InPass>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PassListError {
    /// The words are no list, or one of its commands is malformed.
    List(ListError),
    /// The first command of the list is not the targets of the pass.
    NoTargetsFirst,
    /// The targets are given a second time.
    TargetsAgain { word_index: usize },
    /// A command of a compute list.
    CommandOfAnotherEncoder { word_index: usize },
    /// A draw before any pipeline was set.
    DrawWithoutPipeline { word_index: usize },
    /// A draw by the results of a step, and the last step before it does not write its results
    /// there, or there is none.
    NoStepForTheResults { word_index: usize },
    /// A step whose results do not lie behind those of the step before it: where another step
    /// writes, or out of the order the recorder places them in.
    ResultsOfTwoSteps { word_index: usize },
}

impl From<ListError> for PassListError {
    fn from(error: ListError) -> Self {
        PassListError::List(error)
    }
}

/// Collects one pass in the order its commands are to run.
#[derive(Clone, Debug)]
pub struct PassListRecorder {
    writer: ListWriter,
}

impl PassListRecorder {
    /// A pass on these targets.
    pub fn new(targets: &PassTargets) -> Self {
        let mut writer = ListWriter::new();
        writer.counted.targets(targets);
        write_targets(&mut writer, targets);
        Self { writer }
    }

    /// The pass starts and ends its targets as `now` says in place of `before`, the targets it
    /// was begun on: the same textures in the same slots. Whether it was done.
    pub fn start_as(&mut self, before: &PassTargets, now: &PassTargets) -> bool {
        let done = write_targets_again(&mut self.writer, now);
        if done {
            self.writer.counted.other_targets(before, now);
        }
        done
    }

    /// A pass without targets, over this area.
    pub fn without_targets(area: AreaWithoutTargets) -> Self {
        let mut writer = ListWriter::new();
        write_area_without_targets(&mut writer, area);
        Self { writer }
    }

    /// A zeroed piece of the list's upload bytes to fill in, and its place. Nothing if the
    /// list's upload bytes would outgrow what an offset can name.
    pub fn upload(&mut self, byte_count: usize) -> Option<(&mut [u8], UploadOffset)> {
        self.writer.upload(byte_count)
    }

    /// `byte_count` of the upload bytes from `offset` on, as they stand now.
    pub fn uploaded(&self, offset: UploadOffset, byte_count: usize) -> &[u8] {
        self.writer.uploaded(offset, byte_count)
    }

    /// A zeroed piece of the list's upload bytes for the results of a step of `kernel`, apart
    /// from every other piece (`STEP_RESULTS_ALIGNMENT_BYTE_COUNT`). Nothing as for `upload`.
    pub fn upload_for_the_results_of_a_step(&mut self, kernel: StepKernel) -> Option<UploadOffset> {
        self.writer
            .upload_apart(kernel.results_byte_count(), STEP_RESULTS_ALIGNMENT_BYTE_COUNT)
            .map(|(_, offset)| offset)
    }

    /// A program the list runs traces rays (`RecordedList::waits_for_ray_structures`).
    pub fn a_program_traces(&mut self) {
        self.writer.a_program_traces = true;
    }

    /// Appends `command`. What comes back says where its open operands stand
    /// (`crate::Address::Late`); for a command without one it holds nothing.
    pub fn record(&mut self, command: PassCommand) -> LateWords {
        self.writer.counted.a_pass_command(&command);
        write_pass_command(&mut self.writer, command)
    }

    /// A render command of `crate::list`: an argument of a stage, or mesh threadgroups.
    pub fn record_render(&mut self, command: Command) {
        self.writer.counted.a_command(&command);
        write_command(&mut self.writer, command);
    }

    pub fn finish(self) -> RecordedList {
        self.writer.finish()
    }
}

/// Reads a pass list back, with the checks the native side makes before it opens the pass, as
/// far as they need no host. `upload_byte_count` is how many upload bytes come with the words.
pub fn read_pass_list(words: &[u64], upload_byte_count: usize) -> Result<PassList, PassListError> {
    let raw = raw_commands(words)?;
    let (first, rest) = raw.split_first().ok_or(PassListError::NoTargetsFirst)?;
    let (targets, area_without_targets) = match first.kind {
        KIND_BEGIN_PASS => (read_targets(first)?, None),
        KIND_BEGIN_PASS_WITHOUT_TARGETS => {
            let no_targets = PassTargets {
                colours: Vec::new(),
                depth: None,
                array_length: 0,
            };
            (no_targets, Some(read_area_without_targets(first)?))
        }
        _ => return Err(PassListError::NoTargetsFirst),
    };
    let mut commands = Vec::with_capacity(rest.len());
    let mut pipeline_is_set = false;
    for raw in rest {
        let word_index = raw.word_index;
        if matches!(raw.kind, KIND_BEGIN_PASS | KIND_BEGIN_PASS_WITHOUT_TARGETS) {
            return Err(PassListError::TargetsAgain { word_index });
        }
        let command = match read_pass_command(raw, upload_byte_count) {
            Some(command) => InPass::Pass(command?),
            None => InPass::Render(read_command(raw, upload_byte_count)?),
        };
        if matches!(command, InPass::Render(of_a_list) if of_a_list.encoder() != Encoder::Render) {
            return Err(PassListError::CommandOfAnotherEncoder { word_index });
        }
        pipeline_is_set |= matches!(command, InPass::Pass(PassCommand::SetPipeline(_)));
        if command.is_draw() && !pipeline_is_set {
            return Err(PassListError::DrawWithoutPipeline { word_index });
        }
        commands.push(command);
    }
    check_steps(rest, &commands)?;
    Ok(PassList {
        targets,
        area_without_targets,
        commands,
    })
}

/// The results of the steps rise through the list, as the recorder places them, so no two
/// steps write the same; a draw by the results of a step stands behind its step with no other
/// step between them. One walk, as the native check makes it.
fn check_steps(raw: &[crate::words::RawCommand], commands: &[InPass]) -> Result<(), PassListError> {
    let mut results_of_the_last_step = None;
    for (raw, command) in raw.iter().zip(commands) {
        let word_index = raw.word_index;
        match command {
            InPass::Pass(PassCommand::StepBeforeThePass { results, .. }) => {
                if results_of_the_last_step.is_some_and(|of_the_last: UploadOffset| results.0 <= of_the_last.0) {
                    return Err(PassListError::ResultsOfTwoSteps { word_index });
                }
                results_of_the_last_step = Some(*results);
            }
            InPass::Pass(PassCommand::DrawMeshThreadgroupsOfAStep { results, .. } | PassCommand::DrawOfAStep { results, .. })
                if results_of_the_last_step != Some(*results) =>
            {
                return Err(PassListError::NoStepForTheResults { word_index });
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
