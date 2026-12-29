use super::*;
use crate::image::test_image::TestImageBuilder;
use crate::image::{Image, Layout};

/// `sub rsp, 0x28; mov eax, [rcx + displacement]; add rsp, 0x28; ret`
fn field_reader(displacement: u32) -> Vec<u8> {
    let mut code = vec![0x48, 0x83, 0xec, 0x28, 0x8b, 0x81];
    code.extend(displacement.to_le_bytes());
    code.extend([0x48, 0x83, 0xc4, 0x28, 0xc3]);
    code
}

fn shape_of(code: &[u8], listed: bool, entry_in_code: u32) -> FunctionShape {
    let mut builder = TestImageBuilder::new().code(code);
    if listed {
        builder = builder.function_chunk(0, code.len() as u32);
    }
    let built = builder.build();
    let image = Image::parse(&built.file_bytes, Layout::File, None).unwrap();
    shape_of_function(&image, built.code_start + entry_in_code).unwrap()
}

#[test]
fn a_moved_field_keeps_the_shape_and_stays_readable() {
    let before = shape_of(&field_reader(0x12780), true, 0);
    let after = shape_of(&field_reader(0x12790), true, 0);
    assert_eq!(before.own_hash(), after.own_hash());
    assert_eq!(before.instructions[1].memory_displacement, Some(0x12780));
    assert_eq!(after.instructions[1].memory_displacement, Some(0x12790));
}

#[test]
fn another_register_is_another_shape() {
    let mut other = field_reader(0x12780);
    other[5] = 0x82; // [rdx + displacement]
    assert_ne!(
        shape_of(&field_reader(0x12780), true, 0).own_hash(),
        shape_of(&other, true, 0).own_hash()
    );
}

#[test]
fn small_immediates_belong_to_the_shape_and_large_ones_do_not() {
    let compare_with = |value: u32| {
        let mut code = vec![0x81, 0xf9];
        code.extend(value.to_le_bytes());
        code.push(0xc3);
        shape_of(&code, true, 0)
    };
    assert_ne!(compare_with(1).own_hash(), compare_with(5).own_hash());
    assert_eq!(compare_with(0x12780).own_hash(), compare_with(0x12790).own_hash());
    assert_eq!(compare_with(0x12790).instructions[0].immediate, Some(0x12790));
}

#[test]
fn the_method_number_of_an_indirect_call_belongs_to_the_shape() {
    let call_method = |displacement: u32| {
        let mut code = vec![0xff, 0x90];
        code.extend(displacement.to_le_bytes());
        code.push(0xc3);
        shape_of(&code, true, 0)
    };
    assert_ne!(call_method(0x490).own_hash(), call_method(0x3f8).own_hash());
}

#[test]
fn a_function_without_unwind_entry_ends_at_its_jump() {
    // add rcx, 0x12780; jmp +0; then other code
    let code = [
        0x48, 0x81, 0xc1, 0x80, 0x27, 0x01, 0x00, 0xe9, 0x00, 0x00, 0x00, 0x00, 0x90, 0x90, 0xc3,
    ];
    let shape = shape_of(&code, false, 0);
    assert_eq!(shape.instructions.len(), 2);
    assert_eq!(shape.instructions[0].immediate, Some(0x12780));
    assert_eq!(shape.extent().end - shape.extent().start, 12);
}

#[test]
fn a_moved_call_target_keeps_the_own_hash_but_the_deep_hash_sees_what_is_called() {
    // caller: call callee; ret.  Two callees with different bodies, 16 bytes apart.
    let image_with_callee_at = |callee_offset: u8| {
        let mut code = vec![0x90u8; 48];
        code[0..5].copy_from_slice(&[0xe8, callee_offset - 5, 0, 0, 0]);
        code[5] = 0xc3;
        code[16..18].copy_from_slice(&[0x31, 0xc0]); // xor eax, eax
        code[18] = 0xc3;
        code[32..34].copy_from_slice(&[0x31, 0xc9]); // xor ecx, ecx
        code[34] = 0xc3;
        TestImageBuilder::new()
            .code(&code)
            .function_chunk(0, 6)
            .function_chunk(16, 19)
            .function_chunk(32, 35)
            .build()
    };
    let (first, second) = (image_with_callee_at(16), image_with_callee_at(32));
    let first_image = Image::parse(&first.file_bytes, Layout::File, None).unwrap();
    let second_image = Image::parse(&second.file_bytes, Layout::File, None).unwrap();
    let (mut first_reader, mut second_reader) = (ShapeReader::new(&first_image), ShapeReader::new(&second_image));
    let entry = first.code_start;
    assert_eq!(
        first_reader.shape(entry).unwrap().own_hash(),
        second_reader.shape(entry).unwrap().own_hash()
    );
    assert_ne!(first_reader.deep_hash(entry), second_reader.deep_hash(entry));
    assert_eq!(
        first_reader.shape(entry).unwrap().outside_targets().collect::<Vec<_>>(),
        [entry + 16]
    );
}

#[test]
fn a_thread_storage_read_and_its_rewrite_by_the_loader_have_one_shape() {
    // mov rax, gs:[0x58]; ret
    let original = [0x65, 0x48, 0x8b, 0x04, 0x25, 0x58, 0x00, 0x00, 0x00, 0xc3];
    // call +11; nop dword ptr [rax]; ret
    let rewritten = [0xe8, 0x0b, 0x00, 0x00, 0x00, 0x0f, 0x1f, 0x40, 0x00, 0xc3];
    let (original, rewritten) = (shape_of(&original, true, 0), shape_of(&rewritten, true, 0));
    assert_eq!(original.own_hash(), rewritten.own_hash());
    assert_eq!(rewritten.instructions.len(), 2);
    assert_eq!(rewritten.outside_targets().count(), 0);
}

#[test]
fn the_prefix_hash_needs_only_the_first_instructions() {
    let mut long = vec![0x90u8; PREFIX_INSTRUCTION_COUNT];
    long.extend([0x31, 0xc0, 0xc3]);
    let mut other_end = vec![0x90u8; PREFIX_INSTRUCTION_COUNT];
    other_end.extend([0x31, 0xc9, 0xc3]);
    let (long, other_end) = (shape_of(&long, true, 0), shape_of(&other_end, true, 0));
    assert_eq!(long.prefix_hash(), other_end.prefix_hash());
    assert_ne!(long.own_hash(), other_end.own_hash());
}
