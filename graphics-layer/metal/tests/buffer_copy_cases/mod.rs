//! Cases of `gpu_pass` about the copies of a compute list that read or write a buffer
//! (`native/metal4_buffer_copies.h`): bytes between buffers, a box of a buffer's rows into a
//! texture and back, and copies the native side refuses before anything is encoded.
use crate::copy_cases::{fill, level, run_copies};
use crate::gpu_host::{SharedBuffer, TestHost};
use crate::header_values;
use crate::pass_host::{TEXTURE_COLOUR, TEXTURE_DEPTH, assert_picture, render_target, texture};
use crate::pass_scene::Scene;
use crate::picture::{Area, BLACK, BLUE, Picture, RED, RIGHT_HALF, SIDE};
use graphics_layer_metal::list::{BoxBytes, BufferBytes, BufferHandle, Command};
use std::ffi::c_void;

const BYTES_OF_A_PIXEL: u32 = 4;
/// Longer than a row of the box, as memory with rows of an alignment of its own has them.
const ROW_BYTE_COUNT: u32 = 2 * SIDE * BYTES_OF_A_PIXEL;
/// What the bytes between the rows hold, which no copy reads or writes.
const BETWEEN_THE_ROWS: u8 = 0xAA;

unsafe extern "C" {
    fn graphics_layer_test_host_handle_of_the_newest_buffer(host: *mut c_void) -> u64;
}

/// A buffer of the test host with what a copy names it by.
pub struct NamedBuffer {
    memory: SharedBuffer,
    handle: BufferHandle,
}

impl NamedBuffer {
    pub fn holding(host: &TestHost, bytes: &[u8]) -> Self {
        let mut memory = host.buffer(bytes.len()).expect("inside the memory cap");
        memory.numbers::<u8>().copy_from_slice(bytes);
        // SAFETY: a live host.
        let handle = BufferHandle(unsafe { graphics_layer_test_host_handle_of_the_newest_buffer(host.native()) });
        Self { memory, handle }
    }

    pub fn from(&self, first_byte: u64) -> BufferBytes {
        BufferBytes {
            buffer: self.handle,
            first_byte,
        }
    }

    pub fn bytes(&mut self) -> &[u8] {
        self.memory.numbers::<u8>()
    }
}

pub fn copies_with_buffers_move_the_bytes_asked(scene: &Scene) {
    let host = &scene.host;

    // Bytes of one buffer to another: the span asked and nothing around it.
    let counted: Vec<u8> = (0..96).collect();
    let source = NamedBuffer::holding(host, &counted);
    let mut target = NamedBuffer::holding(host, &[0xEE; 96]);
    let between_buffers = Command::CopyBuffer {
        source: source.from(16),
        target: target.from(32),
        byte_count: 48,
    };
    run_copies(host, &[between_buffers]).assert_ran_to_the_end();
    let mut expected = vec![0xEE; 96];
    expected[32..80].copy_from_slice(&counted[16..64]);
    assert_eq!(target.bytes(), expected, "bytes between two buffers");

    // Rows in a buffer, each longer than the box is wide: red in the left half of the box,
    // blue in the right. Into the right half of a black texture.
    let (half, rows) = (SIDE / 2, SIDE);
    let mut bytes_of_rows = vec![BETWEEN_THE_ROWS; (ROW_BYTE_COUNT * rows) as usize];
    for row in 0..rows {
        for column in 0..half {
            let first = (row * ROW_BYTE_COUNT + column * BYTES_OF_A_PIXEL) as usize;
            let colour = if column < half / 2 { RED } else { BLUE };
            bytes_of_rows[first..first + 4].copy_from_slice(&colour);
        }
    }
    let rows_in_memory = NamedBuffer::holding(host, &bytes_of_rows);
    let picture = render_target(host, TEXTURE_COLOUR, 0);
    fill(host, picture, 0, BLACK);
    let size = [half, rows, 1];
    let into_the_texture = Command::CopyBufferToTexture {
        source: BoxBytes {
            bytes: rows_in_memory.from(0),
            row_byte_count: ROW_BYTE_COUNT,
            image_byte_count: ROW_BYTE_COUNT * rows,
        },
        size,
        target: level(picture, 0),
        target_origin: [half, 0, 0],
    };
    run_copies(host, &[into_the_texture]).assert_ran_to_the_end();
    let blue_quarter = Area {
        x: half + half / 2,
        width: half / 2,
        ..RIGHT_HALF
    };
    let expected_picture = Picture::of_one_colour(BLACK).with(RIGHT_HALF, RED).with(blue_quarter, BLUE);
    assert_picture(host, picture, 0, &expected_picture, "rows of a buffer in the right half");

    // The same box back into a buffer: the rows, and the bytes between them as they were.
    let mut read_back = NamedBuffer::holding(host, &vec![BETWEEN_THE_ROWS; bytes_of_rows.len()]);
    let out_of_the_texture = Command::CopyTextureToBuffer {
        source: level(picture, 0),
        source_origin: [half, 0, 0],
        size,
        target: BoxBytes {
            bytes: read_back.from(0),
            row_byte_count: ROW_BYTE_COUNT,
            image_byte_count: ROW_BYTE_COUNT * rows,
        },
    };
    run_copies(host, &[out_of_the_texture]).assert_ran_to_the_end();
    assert!(read_back.bytes() == bytes_of_rows, "a box of a texture in the rows of a buffer");
}

pub fn copies_with_buffers_that_cannot_be_made_never_reach_the_gpu(scene: &Scene) {
    let host = &scene.host;
    let buffer = NamedBuffer::holding(host, &[0; 4096]);
    let another = NamedBuffer::holding(host, &[0; 4096]);
    let colour = render_target(host, TEXTURE_COLOUR, 0);
    let depth = texture(host, TEXTURE_DEPTH, 1, 1, true);
    let bytes = |row_byte_count| BoxBytes {
        bytes: buffer.from(0),
        row_byte_count,
        image_byte_count: row_byte_count * 4,
    };
    let into = |target, source, size, target_origin| Command::CopyBufferToTexture {
        source,
        size,
        target: level(target, 0),
        target_origin,
    };
    let between = |source, target, byte_count| Command::CopyBuffer {
        source,
        target,
        byte_count,
    };
    const UNKNOWN: &str = "GRAPHICS_LAYER_LIST_UNKNOWN_BUFFER";
    const DO_NOT_FIT: &str = "GRAPHICS_LAYER_LIST_TEXTURES_DO_NOT_FIT_THE_COPY";
    let refusals = [
        (
            "a buffer the host does not know",
            between(
                BufferBytes {
                    buffer: BufferHandle(u64::MAX),
                    first_byte: 0,
                },
                another.from(0),
                16,
            ),
            UNKNOWN,
        ),
        (
            "bytes that go on past the end of their buffer",
            between(buffer.from(4090), another.from(0), 16),
            UNKNOWN,
        ),
        (
            "bytes onto bytes the copy reads",
            between(buffer.from(0), buffer.from(8), 16),
            "GRAPHICS_LAYER_LIST_BUFFERS_DO_NOT_FIT_THE_COPY",
        ),
        (
            "rows shorter than the box",
            into(colour, bytes(8), [4, 4, 1], [0, 0, 0]),
            DO_NOT_FIT,
        ),
        (
            "rows that are not whole texels",
            into(colour, bytes(18), [4, 4, 1], [0, 0, 0]),
            DO_NOT_FIT,
        ),
        (
            "a box that leaves its level",
            into(colour, bytes(64), [4, 4, 1], [SIDE - 2, 0, 0]),
            DO_NOT_FIT,
        ),
        (
            "a texture that holds depth",
            into(depth, bytes(64), [4, 4, 1], [0, 0, 0]),
            DO_NOT_FIT,
        ),
        (
            "a box whose rows go on past the end of the buffer",
            into(
                colour,
                BoxBytes {
                    bytes: buffer.from(4096 - 64),
                    row_byte_count: 64,
                    image_byte_count: 256,
                },
                [4, 4, 1],
                [0, 0, 0],
            ),
            UNKNOWN,
        ),
    ];
    for (what, command, status_name) in refusals {
        // A sound copy in front of it: nothing of a list with one mistake is encoded.
        let run = run_copies(host, &[between(buffer.from(0), another.from(0), 16), command]);
        let status = header_values::header_value(include_str!("../../native/metal4_encoder.h"), status_name) as u32;
        assert_eq!((run.list_status, run.sent_to_the_gpu), (status, false), "{what}");
    }
}
