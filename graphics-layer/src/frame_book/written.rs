//! One frame as text a person reads: the pieces of work in the order they were committed,
//! then the frame's sums.
use super::TheLayerSays;
use super::described::{Counts, Kind, Piece};
use crate::pipelines::names::programs_of;
use crate::report::StageReport;
use graphics_layer_metal::fast_hash::{Map as HashMap};
use std::fmt::Write;

fn counts_said(counts: &Counts) -> String {
    let said: Vec<String> = Counts::NAMES
        .iter()
        .zip(counts.as_numbers())
        .filter(|(_, number)| *number != 0)
        .map(|(name, number)| format!("{name} {number}"))
        .collect();
    if said.is_empty() {
        "nothing counted".to_string()
    } else {
        said.join(", ")
    }
}

pub fn text_of(frame: u64, pieces: &[Piece], says: &TheLayerSays) -> String {
    let mut text = String::new();
    let mut sum = Counts::default();
    let (mut words, mut upload) = (0, 0);
    let _ = writeln!(
        text,
        "frame {frame}: {} pieces of work, in the order they were committed",
        pieces.len()
    );
    for (number, piece) in pieces.iter().enumerate() {
        let kind = match piece.kind {
            Kind::Pass => "render pass",
            Kind::Compute => "compute",
            Kind::Upscale => "upscale",
        };
        let _ = writeln!(
            text,
            "\n{number:4}  {kind}{}: {} words, {} bytes carried{}",
            if piece.place == 0 {
                String::new()
            } else {
                format!(" from {}", (says.place)(piece.place))
            },
            piece.word_count,
            piece.upload_byte_count,
            if piece.not_read { "  THE LIST WAS NOT READ BACK" } else { "" }
        );
        for target in &piece.targets {
            let _ = writeln!(
                text,
                "      {}: texture {:#x} ({}) level {} layer {}, {} at the start, {} at the end",
                target.name,
                target.part.texture.0,
                (says.target)(target.part.texture).unwrap_or_else(|| "not in the book of target textures now".to_string()),
                target.part.mip_level,
                target.part.layer,
                target.at_start,
                target.at_end
            );
        }
        if let Some((began, ended)) = piece.on_the_gpu {
            let _ = writeln!(
                text,
                "      on the GPU from {began:.3} ms to {ended:.3} ms ({:.3} ms)",
                ended - began
            );
        }
        for picture in &piece.pictures {
            let _ = writeln!(text, "      held behind it: {picture}");
        }
        if piece.kind != Kind::Upscale {
            let _ = writeln!(text, "      {}", counts_said(&piece.counts));
        }
        if !piece.pipelines.is_empty() {
            let said = |(pipeline, works): (&u64, &u64)| match programs_of(*pipeline) {
                Some(programs) => format!("{pipeline:#x}={programs}*{works}"),
                None => format!("{pipeline:#x}*{works}"),
            };
            let pipelines: Vec<String> = piece.pipelines.iter().zip(&piece.works_of_the_pipelines).map(said).collect();
            let _ = writeln!(text, "      pipelines: {}", pipelines.join(" "));
        }
        sum.add(&piece.counts);
        words += piece.word_count;
        upload += piece.upload_byte_count;
    }
    let of_kind = |kind: Kind| pieces.iter().filter(|piece| piece.kind == kind).count();
    let _ = writeln!(
        text,
        "\nthe frame: {} render passes, {} compute pieces, {} upscales, {words} words, {upload} bytes carried",
        of_kind(Kind::Pass),
        of_kind(Kind::Compute),
        of_kind(Kind::Upscale)
    );
    let _ = writeln!(text, "  {}", counts_said(&sum));
    let intervals: Vec<(f64, f64)> = pieces.iter().filter_map(|piece| piece.on_the_gpu).collect();
    match intervals.len() {
        0 => {
            let _ = writeln!(
                text,
                "  no times of the GPU (the commits were not timed, or the times did not come)"
            );
        }
        timed => {
            let last = intervals.iter().map(|(_, ended)| *ended).fold(0.0, f64::max);
            let _ = writeln!(
                text,
                "  on the GPU: busy {:.3} ms (the intervals of {timed} pieces laid over one another, not their sum), the last piece ended {last:.3} ms after the first began",
                busy_time(&intervals)
            );
        }
    }
    text
}

/// The rows that grew between two askings of what the layer has counted: those whose name
/// holds a word in capitals first (the refusals and what was left to the game), then the rest.
pub fn text_of_what_was_counted(before: &[StageReport], after: &[StageReport]) -> String {
    let counted_before: HashMap<(&str, &str), u64> = before
        .iter()
        .flat_map(|stage| stage.counts.iter().map(|(name, count)| ((stage.name.as_str(), *name), *count)))
        .collect();
    let mut grown: Vec<(bool, String)> = Vec::new();
    for stage in after {
        for (name, count) in &stage.counts {
            let more = count.saturating_sub(counted_before.get(&(stage.name.as_str(), *name)).copied().unwrap_or(0));
            if more != 0 {
                grown.push((!says_a_refusal(name), format!("  {more:8}  {}: {name}", stage.name)));
            }
        }
    }
    grown.sort_by_key(|(is_ordinary, _)| *is_ordinary);
    let mut text = "\nwhat the layer counted by name while the frame was recorded (refusals first):\n".to_string();
    if grown.is_empty() {
        text.push_str("  nothing\n");
    }
    for (_, row) in grown {
        text.push_str(&row);
        text.push('\n');
    }
    text
}

/// A row says a refusal where a word of four letters or more is all in capitals.
fn says_a_refusal(name: &str) -> bool {
    name.split(|letter: char| !letter.is_alphabetic())
        .any(|word| word.len() >= 4 && word.chars().all(char::is_uppercase))
}

/// The time covered by `intervals` together: where two overlap, the time counts once.
pub fn busy_time(intervals: &[(f64, f64)]) -> f64 {
    let mut sorted = intervals.to_vec();
    sorted.sort_by(|one, other| one.0.total_cmp(&other.0));
    let (mut busy, mut covered_up_to) = (0.0, f64::NEG_INFINITY);
    for (began, ended) in sorted {
        let from = began.max(covered_up_to);
        if ended > from {
            busy += ended - from;
            covered_up_to = ended;
        }
    }
    busy
}
