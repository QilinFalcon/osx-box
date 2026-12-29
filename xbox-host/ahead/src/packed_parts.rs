//! The parts of the pipelines a shader database can make.
use crate::shader_database::{Database, Program};
use host::shader_conversion::part::{Container, Part};

/// A part whose programs are still packed: all of them unpacked would fill the memory.
#[derive(Clone, Copy)]
pub enum PackedPart<'a> {
    Alone(Program<'a>),
    Pixel(Program<'a>, bool),
    Mesh(Program<'a>, Option<Program<'a>>, bool),
}

impl PackedPart<'_> {
    pub fn unpacked(self) -> Option<Part> {
        let unpacked = |program: Program<'_>| program.unpacked().map(Container::from);
        Some(match self {
            Self::Alone(program) => Part::Alone(unpacked(program)?),
            Self::Pixel(program, has_a_second_source) => Part::Pixel { program: unpacked(program)?, has_a_second_source },
            Self::Mesh(mesh, pixel, has_a_second_source) => {
                let pixel = match pixel {
                    Some(pixel) => Some(unpacked(pixel)?),
                    None => None,
                };
                Part::Mesh { mesh: unpacked(mesh)?, pixel, has_a_second_source }
            }
        })
    }
}

/// Every part a pipeline of the database can have. Some come more than once.
pub fn parts<'a>(database: &Database<'a>) -> Vec<PackedPart<'a>> {
    let alone = database.compute.iter().chain(database.first_stages.iter().filter(|program| !program.is_a_mesh_program));
    let of_the_passes = database.passes.iter().filter_map(|pass| match pass.pixel {
        pixel if pass.first.is_a_mesh_program => Some(PackedPart::Mesh(pass.first, pixel, pass.has_a_second_source)),
        Some(pixel) => Some(PackedPart::Pixel(pixel, pass.has_a_second_source)),
        None => None,
    });
    alone.map(|program| PackedPart::Alone(*program)).chain(of_the_passes).collect()
}
