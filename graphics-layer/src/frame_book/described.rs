//! What one piece of committed work holds: the counts its recorder made while it wrote the
//! list, and for a frame written down whole the targets and pipelines read back from the
//! list itself. Nothing of the game is read.
pub use graphics_layer_metal::counted::Counted as Counts;
use graphics_layer_metal::list::{Command, RecordedList, read_list};
use graphics_layer_metal::native_library::Work;
use graphics_layer_metal::pass_list::{InPass, read_pass_list};
use graphics_layer_metal::render_pass::{AtEnd, AtStart, PassCommand, PassTargets, TexturePart};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A whole render pass.
    Pass,
    /// Dispatches, copies and what makes ray structures.
    Compute,
    Upscale,
}

/// One target of a pass as the list names it: the layer's handle of the texture, the level
/// and layer, and what the pass does with it at its start and end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub name: String,
    pub part: TexturePart,
    pub at_start: &'static str,
    pub at_end: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub kind: Kind,
    /// The word the recorder gave the list for where the work comes from; 0: none.
    pub place: u64,
    pub word_count: u64,
    /// The bytes the list carries with it: arguments and what was staged into the list.
    pub upload_byte_count: u64,
    pub targets: Vec<Target>,
    /// The distinct pipelines the piece sets, in the order of their first use.
    pub pipelines: Vec<u64>,
    /// How many draws or dispatches each of them has, in the same order.
    pub works_of_the_pipelines: Vec<u64>,
    pub counts: Counts,
    /// When the GPU began and ended the piece, in milliseconds from the first piece of the
    /// frame; nothing where the commit was not timed or its times did not come.
    pub on_the_gpu: Option<(f64, f64)>,
    /// What the targets held behind the piece, where pictures were asked for (`pictures`).
    pub pictures: Vec<String>,
    /// The list could not be read back; its counts are empty. Never seen is the expectation.
    pub not_read: bool,
}

fn at_start<Cleared>(at_start: &AtStart<Cleared>) -> &'static str {
    match at_start {
        AtStart::Undefined => "undefined",
        AtStart::Kept => "kept",
        AtStart::Cleared(_) => "cleared",
    }
}

fn at_end(at_end: AtEnd) -> &'static str {
    match at_end {
        AtEnd::Stored => "stored",
        AtEnd::Discarded => "discarded",
    }
}

pub(super) fn targets_of(targets: &PassTargets) -> Vec<Target> {
    let mut said = Vec::new();
    for (index, colour) in targets.colours.iter().enumerate() {
        if let Some(colour) = colour {
            said.push(Target {
                name: format!("colour {index}"),
                part: colour.part,
                at_start: at_start(&colour.at_start),
                at_end: at_end(colour.at_end),
            });
        }
    }
    if let Some(depth) = &targets.depth {
        said.push(Target {
            name: "depth".to_string(),
            part: depth.part,
            at_start: at_start(&depth.depth_at_start),
            at_end: at_end(depth.depth_at_end),
        });
        if let Some((stencil_at_start, stencil_at_end)) = &depth.stencil {
            said.push(Target {
                name: "stencil".to_string(),
                part: depth.part,
                at_start: at_start(stencil_at_start),
                at_end: at_end(*stencil_at_end),
            });
        }
    }
    said
}

/// The distinct pipelines of a list in the order of their first use, and the works of each.
/// `commands`: the pipeline a command sets, or nothing for a draw or a dispatch.
fn by_pipeline(commands: impl Iterator<Item = Option<u64>>) -> (Vec<u64>, Vec<u64>) {
    let (mut pipelines, mut works) = (Vec::new(), Vec::new());
    let mut now = None;
    for command in commands {
        match command {
            Some(set) => {
                now = Some(pipelines.iter().position(|pipeline| *pipeline == set).unwrap_or_else(|| {
                    pipelines.push(set);
                    works.push(0);
                    pipelines.len() - 1
                }));
            }
            None => works[now.unwrap_or_default()..].iter_mut().take(1).for_each(|count| *count += 1),
        }
    }
    (pipelines, works)
}

fn piece_of_a_list(kind: Kind, list: &RecordedList, whole: bool) -> Piece {
    let (words, upload) = (list.words(), list.upload_bytes());
    let mut piece = Piece {
        kind,
        place: list.place(),
        word_count: words.len() as u64,
        upload_byte_count: upload.len() as u64,
        targets: Vec::new(),
        pipelines: Vec::new(),
        works_of_the_pipelines: Vec::new(),
        counts: *list.counted(),
        on_the_gpu: None,
        pictures: Vec::new(),
        not_read: false,
    };
    if !whole {
        return piece;
    }
    match kind {
        Kind::Pass => match read_pass_list(words, upload.len()) {
            Ok(pass) => {
                piece.targets = targets_of(&pass.targets);
                (piece.pipelines, piece.works_of_the_pipelines) = by_pipeline(pass.commands.iter().filter_map(|command| match command {
                    InPass::Pass(PassCommand::SetPipeline(pipeline)) => Some(Some(pipeline.0)),
                    command => command.is_draw().then_some(None),
                }));
            }
            Err(_) => piece.not_read = true,
        },
        Kind::Compute | Kind::Upscale => match read_list(words, upload.len()) {
            Ok(commands) => {
                (piece.pipelines, piece.works_of_the_pipelines) = by_pipeline(commands.iter().filter_map(|command| match command {
                    Command::SetComputePipeline(pipeline) => Some(Some(pipeline.0)),
                    Command::Dispatch { .. } | Command::DispatchByABoundedRecord { .. } => Some(None),
                    _ => None,
                }));
            }
            Err(_) => piece.not_read = true,
        },
    }
    piece
}

/// What `work` holds. Its counts are the ones its recorder made (`RecordedList::counted`);
/// only for a frame written down `whole` is the list read back, for its targets and pipelines.
pub fn piece_of(work: &Work, whole: bool) -> Piece {
    match work {
        Work::Pass(list) => piece_of_a_list(Kind::Pass, list, whole),
        Work::Compute(list) => piece_of_a_list(Kind::Compute, list, whole),
        Work::Upscale(..) => Piece {
            kind: Kind::Upscale,
            place: 0,
            word_count: 0,
            upload_byte_count: 0,
            targets: Vec::new(),
            pipelines: Vec::new(),
            works_of_the_pipelines: Vec::new(),
            counts: Counts::default(),
            on_the_gpu: None,
            pictures: Vec::new(),
            not_read: false,
        },
    }
}
