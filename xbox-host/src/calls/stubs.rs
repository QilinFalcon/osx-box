//! The x86 instructions in front of a watched function. The game's registers, its words on
//! the stack and the answer pass through them unchanged; what they write is `super::Call`.
//!
//! A stub names its function and goes to the part all share. That part has a frame of one
//! fixed size, told to Windows, so that a fault behind it still finds its way to the game.

pub const CALL_BYTE_COUNT: usize = 128;
pub const STUB_BYTE_COUNT: usize = 16;

/// How many words of its caller's stack a function may take besides the four in registers.
/// `CreateWindowExA` takes eight, the most of all.
const STACK_WORDS: i32 = 16;
const FRAME: i32 = 0xe8;
/// Room of its own in the frame, above the callee's words.
const CALL: i32 = 0xa0;
const NUMBER: i32 = 0xa8;
const FUNCTION: i32 = 0xb0;

/// Behind the address of each function, how often it was called.
pub const MOST_FUNCTIONS: usize = 4096;

/// `mov eax, function` and a jump to the shared part, `distance` bytes behind this stub.
pub fn stub(function: u32, distance: i32) -> [u8; STUB_BYTE_COUNT] {
    let mut code = [0xcc; STUB_BYTE_COUNT];
    code[0] = 0xb8;
    code[1..5].copy_from_slice(&function.to_le_bytes());
    code[5] = 0xe9;
    code[6..10].copy_from_slice(&(distance - 10).to_le_bytes());
    code
}

/// The part all stubs share, for `calls` (a `Calls`) with `call_count` places and `targets`,
/// the addresses of the functions by their number and behind them
/// their counts.
pub fn shared(calls: u64, call_count: usize, targets: u64) -> Vec<u8> {
    let mut code = Vec::new();
    let mut put = |bytes: &[u8], word: Option<i32>| {
        code.extend_from_slice(bytes);
        code.extend(word.into_iter().flat_map(i32::to_le_bytes));
    };
    put(&[0x48, 0x81, 0xec], Some(FRAME)); // sub rsp, FRAME
    put(&[0x89, 0x84, 0x24], Some(FUNCTION)); // mov [rsp+FUNCTION], eax
    put(&[0x49, 0xba], None); // mov r10, calls
    put(&calls.to_le_bytes(), None);
    put(&[0x41, 0xbb], Some(1)); // mov r11d, 1
    put(&[0xf0, 0x4d, 0x0f, 0xc1, 0x1a], None); // lock xadd [r10], r11
    put(&[0x49, 0xff, 0xc3], None); // inc r11
    put(&[0x4c, 0x89, 0x9c, 0x24], Some(NUMBER)); // mov [rsp+NUMBER], r11
    put(&[0x44, 0x89, 0xd8], None); // mov eax, r11d
    put(&[0x25], Some(call_count as i32 - 1)); // and eax, call_count - 1
    put(&[0x48, 0xc1, 0xe0, CALL_BYTE_COUNT.ilog2() as u8], None); // shl rax, 7
    put(&[0x4d, 0x8d, 0x94, 0x02], Some(CALL_BYTE_COUNT as i32)); // lea r10, [r10+rax+128]
    put(&[0x4c, 0x89, 0x94, 0x24], Some(CALL)); // mov [rsp+CALL], r10
    put(&[0x4d, 0x89, 0x1a], None); // mov [r10], r11
    put(&[0x8b, 0x84, 0x24], Some(FUNCTION)); // mov eax, [rsp+FUNCTION]
    put(&[0x41, 0x89, 0x42, 0x08], None); // mov [r10+8], eax
    put(&[0x65, 0x8b, 0x04, 0x25], Some(0x48)); // mov eax, gs:[48h], the thread
    put(&[0x41, 0x89, 0x42, 0x0c], None); // mov [r10+0Ch], eax
    put(&[0x49, 0x89, 0x4a, 0x10], None); // mov [r10+10h], rcx
    put(&[0x49, 0x89, 0x52, 0x18], None); // mov [r10+18h], rdx
    put(&[0x4d, 0x89, 0x42, 0x20], None); // mov [r10+20h], r8
    put(&[0x4d, 0x89, 0x4a, 0x28], None); // mov [r10+28h], r9
    put(&[0x48, 0x8b, 0x84, 0x24], Some(FRAME)); // mov rax, [rsp+FRAME], where it goes back to
    put(&[0x49, 0x89, 0x42, 0x30], None); // mov [r10+30h], rax
    put(&[0x41, 0xc7, 0x42, 0x44], Some(0)); // mov dword [r10+44h], 0
    put(&[0x48, 0xa1], None); // mov rax, [7FFE0008h], the time since the start
    put(&0x7ffe_0008_u64.to_le_bytes(), None);
    put(&[0x49, 0x89, 0x42, 0x48], None); // mov [r10+48h], rax
    for word in 0..STACK_WORDS {
        put(&[0x48, 0x8b, 0x84, 0x24], Some(FRAME + 8 + 0x20 + word * 8)); // mov rax, [the caller's word]
        put(&[0x48, 0x89, 0x84, 0x24], Some(0x20 + word * 8)); // mov [the callee's], rax
    }
    put(&[0x8b, 0x84, 0x24], Some(FUNCTION)); // mov eax, [rsp+FUNCTION]
    put(&[0x49, 0xbb], None); // mov r11, targets
    put(&targets.to_le_bytes(), None);
    put(&[0xf0, 0x49, 0xff, 0x84, 0xc3], Some(MOST_FUNCTIONS as i32 * 8)); // lock inc qword [r11+rax*8+...]
    put(&[0x41, 0xff, 0x14, 0xc3], None); // call [r11+rax*8]
    put(&[0x4c, 0x8b, 0x94, 0x24], Some(CALL)); // mov r10, [rsp+CALL]
    put(&[0x4c, 0x8b, 0x9c, 0x24], Some(NUMBER)); // mov r11, [rsp+NUMBER]
    put(&[0x4d, 0x3b, 0x1a], None); // cmp r11, [r10]: a long call may have lost its place
    put(&[0x75, 0x19], None); // jne to the end
    put(&[0x49, 0x89, 0x42, 0x38], None); // mov [r10+38h], rax
    put(&[0x65, 0x44, 0x8b, 0x1c, 0x25], Some(0x68)); // mov r11d, gs:[68h], the last error
    put(&[0x45, 0x89, 0x5a, 0x40], None); // mov [r10+40h], r11d
    put(&[0x41, 0xc7, 0x42, 0x44], Some(1)); // mov dword [r10+44h], 1
    put(&[0x48, 0x81, 0xc4], Some(FRAME)); // add rsp, FRAME
    put(&[0xc3], None); // ret
    code
}

/// `UNWIND_INFO`: one instruction of seven bytes that takes `FRAME` from the stack.
pub const UNWIND: [u8; 8] = {
    let words = (FRAME / 8) as u16;
    [1, 7, 2, 0, 7, 0x01, words as u8, (words >> 8) as u8]
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_jump_over_a_lost_place_ends_at_the_end() {
        let code = shared(0, 8192, 0);
        let jump = code.windows(5).position(|bytes| bytes == [0x4d, 0x3b, 0x1a, 0x75, 0x19]).unwrap() + 5;
        assert_eq!(code[jump + 0x19..][..3], [0x48, 0x81, 0xc4]);
        assert_eq!(FRAME % 16, 8, "the callee's stack is even");
        assert!(0x20 + STACK_WORDS * 8 <= CALL && FUNCTION + 8 <= FRAME);
    }

    #[test]
    fn a_stub_jumps_to_the_shared_part() {
        let stub = stub(0x1234, -0x100);
        assert_eq!((stub[0], &stub[1..5]), (0xb8, &0x1234_u32.to_le_bytes()[..]));
        assert_eq!(stub[6..10], (-0x100_i32 - 10).to_le_bytes());
    }
}
