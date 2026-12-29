//! What a list holds, counted while it is recorded: every command passes its recorder once,
//! and the count goes with the finished list (`RecordedList::counted`). Nothing reads the
//! list a second time for it.
use crate::list::Command;
use crate::render_pass::{AtStart, PassCommand, PassTargets, PrimitiveType};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counted {
    pub draws: u64,
    /// Of the draws: those whose counts a step of the list reads on the GPU, so that the
    /// vertices, instances and triangles below do not hold them.
    pub draws_counted_on_the_gpu: u64,
    pub mesh_draws: u64,
    /// Vertices or indices times instances, where the call says them.
    pub vertices: u64,
    pub instances: u64,
    pub triangles: u64,
    pub pipelines_set: u64,
    pub barriers: u64,
    pub dispatches: u64,
    /// Of the dispatches: those whose counts stand in a record the GPU reads.
    pub dispatches_by_a_record: u64,
    pub threadgroups: u64,
    pub texture_copies: u64,
    pub buffer_copies: u64,
    pub bytes_copied_between_buffers: u64,
    pub copies_between_a_buffer_and_a_texture: u64,
    pub ray_commands: u64,
    pub steps_before_the_pass: u64,
    pub targets_cleared: u64,
}

impl Counted {
    pub fn add(&mut self, other: &Counted) {
        for (sum, more) in self.as_numbers_mut().into_iter().zip(other.as_numbers()) {
            *sum += more;
        }
    }

    pub const NAMES: [&'static str; 17] = [
        "draws",
        "draws whose counts the GPU reads",
        "mesh draws",
        "vertices",
        "instances",
        "triangles",
        "pipelines set",
        "barriers",
        "dispatches",
        "dispatches by a record",
        "threadgroups",
        "texture copies",
        "buffer copies",
        "bytes copied between buffers",
        "copies between a buffer and a texture",
        "ray commands",
        "steps before the pass",
    ];

    /// In the order of `NAMES`; the cleared targets are said with the targets.
    pub fn as_numbers(&self) -> [u64; 17] {
        [
            self.draws,
            self.draws_counted_on_the_gpu,
            self.mesh_draws,
            self.vertices,
            self.instances,
            self.triangles,
            self.pipelines_set,
            self.barriers,
            self.dispatches,
            self.dispatches_by_a_record,
            self.threadgroups,
            self.texture_copies,
            self.buffer_copies,
            self.bytes_copied_between_buffers,
            self.copies_between_a_buffer_and_a_texture,
            self.ray_commands,
            self.steps_before_the_pass,
        ]
    }

    fn as_numbers_mut(&mut self) -> [&mut u64; 17] {
        [
            &mut self.draws,
            &mut self.draws_counted_on_the_gpu,
            &mut self.mesh_draws,
            &mut self.vertices,
            &mut self.instances,
            &mut self.triangles,
            &mut self.pipelines_set,
            &mut self.barriers,
            &mut self.dispatches,
            &mut self.dispatches_by_a_record,
            &mut self.threadgroups,
            &mut self.texture_copies,
            &mut self.buffer_copies,
            &mut self.bytes_copied_between_buffers,
            &mut self.copies_between_a_buffer_and_a_texture,
            &mut self.ray_commands,
            &mut self.steps_before_the_pass,
        ]
    }
}

/// The triangles of a draw of `count` vertices or indices in each of `instances` instances.
fn triangles(primitive: PrimitiveType, count: u32, instances: u32) -> u64 {
    let of_one = match primitive {
        PrimitiveType::Triangle => count / 3,
        PrimitiveType::TriangleStrip => count.saturating_sub(2),
        PrimitiveType::Point | PrimitiveType::Line | PrimitiveType::LineStrip => 0,
    };
    u64::from(of_one) * u64::from(instances)
}

impl Counted {
    pub(crate) fn a_command(&mut self, command: &Command) {
        let counts = self;
        match command {
            Command::SetComputePipeline(_) => counts.pipelines_set += 1,
            Command::Barrier(_) => counts.barriers += 1,
            Command::Dispatch { threadgroup_counts, .. } => {
                counts.dispatches += 1;
                counts.threadgroups += threadgroup_counts.iter().map(|count| u64::from(*count)).product::<u64>();
            }
            Command::DispatchByABoundedRecord { .. } => {
                counts.dispatches += 1;
                counts.dispatches_by_a_record += 1;
            }
            Command::CopyTexture { .. }
            | Command::CopyTextureLevel { .. }
            | Command::CopyTextureBox { .. }
            | Command::CopyTextureBoxAsBytes { .. } => counts.texture_copies += 1,
            Command::CopyBuffer { byte_count, .. } => {
                counts.buffer_copies += 1;
                counts.bytes_copied_between_buffers += byte_count;
            }
            Command::CopyBufferToTexture { .. } | Command::CopyTextureToBuffer { .. } => counts.copies_between_a_buffer_and_a_texture += 1,
            Command::DrawMeshThreadgroups { .. } => {
                counts.draws += 1;
                counts.mesh_draws += 1;
            }
            Command::Ray(_) => counts.ray_commands += 1,
            Command::BoundARecord { .. }
            | Command::SetArgumentAddress { .. }
            | Command::SetArgumentToUpload { .. }
            | Command::SetStageArgumentAddress { .. }
            | Command::SetStageArgumentToUpload { .. } => {}
        }
    }

    pub(crate) fn a_pass_command(&mut self, command: &PassCommand) {
        let counts = self;
        match command {
            PassCommand::SetPipeline(_) => counts.pipelines_set += 1,
            PassCommand::Barrier(_) => counts.barriers += 1,
            PassCommand::Draw {
                primitive,
                vertex_count: count,
                instance_count,
                ..
            }
            | PassCommand::DrawIndexed {
                primitive,
                index_count: count,
                instance_count,
                ..
            } => {
                counts.draws += 1;
                counts.vertices += u64::from(*count) * u64::from(*instance_count);
                counts.instances += u64::from(*instance_count);
                counts.triangles += triangles(*primitive, *count, *instance_count);
            }
            PassCommand::DrawOfAStep { .. } => {
                counts.draws += 1;
                counts.draws_counted_on_the_gpu += 1;
            }
            PassCommand::DrawMeshThreadgroupsOfAStep { .. } => {
                counts.draws += 1;
                counts.mesh_draws += 1;
                counts.draws_counted_on_the_gpu += 1;
            }
            PassCommand::StepBeforeThePass { .. } => counts.steps_before_the_pass += 1,
            _ => {}
        }
    }

    /// The pass starts on `now` in place of `before`.
    pub(crate) fn other_targets(&mut self, before: &PassTargets, now: &PassTargets) {
        let mut of_before = Self::default();
        of_before.targets(before);
        self.targets_cleared = self.targets_cleared.saturating_sub(of_before.targets_cleared);
        self.targets(now);
    }

    pub(crate) fn targets(&mut self, targets: &PassTargets) {
        let colours = targets
            .colours
            .iter()
            .flatten()
            .filter(|colour| matches!(colour.at_start, AtStart::Cleared(_)))
            .count();
        let depth = targets
            .depth
            .iter()
            .filter(|depth| matches!(depth.depth_at_start, AtStart::Cleared(_)))
            .count();
        let stencil = targets
            .depth
            .iter()
            .filter(|depth| matches!(depth.stencil, Some((AtStart::Cleared(_), _))))
            .count();
        self.targets_cleared += (colours + depth + stencil) as u64;
    }
}
