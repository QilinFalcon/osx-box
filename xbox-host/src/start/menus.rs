//! The menus, the map and all writing keep the size they were made for. The game lays them out
//! for 3840x2160 and never scales them, so on a smaller picture they are too large. The layout
//! goes on in that size, and where it meets the picture it is brought to the picture's.
//! The places and what becomes of them are WinMac's (`virtual_ui.rs`), found here by pattern.
use super::detours::{code_near_the_game, distance, named_at};
use super::{code_of_the_game, write};
use crate::patterns::Pattern;
use crate::settings::{self, Size};

const LAID_OUT: Size = Size { width: 3840, height: 2160 };

/// What answers the layout's questions for the picture's width, its height, and both.
const WIDTH: &str = "8B 05 0E 5A 3B 04 C3";
const HEIGHT: &str = "8B 05 22 5A 3B 04 C3";
const BOTH: &str = "8B 05 FE C0 62 08 89 02 8B 05 FA C0 62 08 41 89 00 C3";

/// Three who ask the same, but mean the picture. The methods for that stand 18h bytes earlier in
/// the table; with each, where its calls name the method.
const MEAN_THE_PICTURE: [(&str, &[(usize, u8)]); 3] = [
    ("48 8B 06 48 89 F1 FF 50 28 89 C7 48 8B 06 48 89 F1 FF 50 20", &[(8, 0x10), (19, 0x08)]),
    ("48 8B 01 FF 50 30 C4 E1 FA 2C 87 34 9A 01 00", &[(5, 0x18)]),
    ("4C 8B 08 41 FF 51 30 C5 F9 6E 07 C4 E2 79 59 0D", &[(6, 0x18)]),
];

/// `mov rax, [rdi] ; call [rax+60h]`: a film is given its part of the picture, at `rdx`.
const A_FILMS_PLACE: &str = "48 8B 07 FF 50 60 48 8B 07 48 89 F9 FF 50 78";
/// `vmovsd [rsi+0Ch], xmm0`: where the pointer is, for finding what it is over on the map.
const POINTER_ON_THE_MAP: &str = "C5 FB 11 46 0C E8 55 D3 EA 02 48 8B 0F 48 89 DA";
/// The pointer's place in the world: by its place in the picture, or by its share of it.
const POINTER_IN_THE_WORLD: &str =
    "C5 FB 10 87 40 01 00 00 48 8B 88 C0 01 00 00 48 8D 54 24 20 49 89 F1 C5 F8 29 02 E8 23 9C 75 00";
const POINTERS_SHARE: u8 = 0xa8;
const WORLD_BY_SHARE: &str = "48 83 EC 38 C5 F8 28 02 48 8D 54 24 20 C5 F8 29 02 E8 0A EB FF FF 90 48 83 C4 38 C3";
/// The share of the picture at a place in it.
const SHARE_OF_THE_PICTURE: &str = "56 57 53 48 83 EC 30 4C 89 C6 48 89 D7 E8 BE E6 FF FF 48 8D 5C 24 28 48 89 C1 48 89 DA E8 2E 4B FB FF";
/// Two that only hand a place in the picture on to the function behind them.
const HAND_A_PLACE_ON: [&str; 2] = [
    "48 83 EC 28 C5 FB 10 02 48 8D 54 24 20 48 83 C1 10 C5 FB 11 02 E8 06 00 00 00 90 48 83 C4 28 C3",
    "48 83 EC 38 C5 F8 28 02 48 8D 54 24 20 48 83 C1 10 C5 F8 29 02 E8 06 00 00 00 90 48 83 C4 38 C3",
];
/// `vmaxss xmm0, xmm0, [least] ; vmulss xmm1, xmm0, xmm2`: the scale of a map's icons, by the height of the map's
/// window over the zoom, is never under `least`, 0.8. The map is at `rcx`.
const LEAST_SCALE_OF_ICONS: &str = "C5 FA 5F 05 69 3C 8D 00 C5 FA 59 CA";
/// Where a map keeps the hash of its name, and that of the pause menu's.
const NAME_OF_A_MAP: u32 = 0x1_ae10;
const THE_PAUSE_MAP: u32 = 0x0d90_a8d1;

/// The names of places on a map, one text each. What a style says of a text's size: the letters' (a whole number,
/// after `cmp byte [r12+25h], 0`, whose answer is used later), the space between letters and between lines
/// (`vmovss xmm2, [r12+..]`), and the outline (`vcvtss2sd xmm2, xmm3, [rax+10h]`). The text is measured afterwards.
const SIZE_OF_A_NAME: &str = "41 80 7C 24 25 00 45 0F B7 44 24 1E 48 8D 15 37 0C D2 03";
const SPACES_IN_A_NAME: [(&str, u8); 2] =
    [("C4 C1 7A 10 54 24 14 48 8D 15 2F 07 D2 03", 0x14), ("C4 C1 7A 10 54 24 10 48 8D 15 24 07 D2 03", 0x10)];
const OUTLINE_OF_A_NAME: &str = "C5 E2 5A 50 10 48 8D 15 E8 1A D2 03";

const CALL: u8 = 0xe8;
const NOTHING: u8 = 0x90;

/// `mov eax, value ; ret`
fn answers(value: u32) -> Vec<u8> {
    [&[0xb8][..], &value.to_le_bytes(), &[0xc3]].concat()
}

/// `mov eax, factor ; vmovd xmm1, eax ; vshufps xmm1, xmm1, xmm1, 0`
fn factor_in_xmm1(factor: f32) -> Vec<u8> {
    [&[0xb8][..], &factor.to_le_bytes(), &[0xc5, 0xf9, 0x6e, 0xc8, 0xc5, 0xf0, 0xc6, 0xc9, 0x00]].concat()
}

/// A film over the whole layout gets the whole picture, its cut the same share of it and at
/// least one point, and its scale. Then on to the film's own method.
fn film_to_the_picture(shown: Size) -> Vec<u8> {
    let smaller = shown.width as f32 / LAID_OUT.width as f32;
    let body = [
        &[0xc7, 0x02][..], // mov dword [rdx], width
        &shown.width.to_le_bytes(),
        &[0xc7, 0x42, 0x04], // mov dword [rdx+4], height
        &shown.height.to_le_bytes(),
        &[0xc5, 0xfa, 0x6f, 0x42, 0x08], // vmovdqu xmm0, [rdx+8]
        &[0xc5, 0xf8, 0x5b, 0xc0],       // vcvtdq2ps xmm0, xmm0
        &factor_in_xmm1(smaller),
        &[0xc5, 0xf8, 0x59, 0xc1],             // vmulps xmm0, xmm0, xmm1
        &[0xc5, 0xf9, 0x5b, 0xc0],             // vcvtps2dq xmm0, xmm0
        &[0xc5, 0xf9, 0xd6, 0x42, 0x08],       // vmovq [rdx+8], xmm0
        &[0xc5, 0xf9, 0x70, 0xc0, 0x0e],       // vpshufd xmm0, xmm0, 0Eh
        &[0xb8, 1, 0, 0, 0],                   // mov eax, 1
        &[0xc5, 0xf9, 0x6e, 0xc8],             // vmovd xmm1, eax
        &[0xc5, 0xf9, 0x70, 0xc9, 0x00],       // vpshufd xmm1, xmm1, 0
        &[0xc4, 0xe2, 0x79, 0x3d, 0xc1],       // vpmaxsd xmm0, xmm0, xmm1
        &[0xc5, 0xf9, 0xd6, 0x42, 0x10],       // vmovq [rdx+10h], xmm0
        &[0xc7, 0x42, 0x2c],                   // mov dword [rdx+2Ch], scale
        &smaller.recip().to_le_bytes(),
    ]
    .concat();
    let height_is_other = [&[0x81, 0x7a, 0x04][..], &LAID_OUT.height.to_le_bytes(), &[0x75, body.len() as u8]].concat();
    let past_both = (height_is_other.len() + body.len()) as u8;
    let width_is_other = [&[0x81, 0x3a][..], &LAID_OUT.width.to_le_bytes(), &[0x75, past_both]].concat();
    // mov rax, [rdi] ; jmp [rax+60h]
    [width_is_other, height_is_other, body, vec![0x48, 0x8b, 0x07, 0xff, 0x60, 0x60]].concat()
}

/// `vmulps xmm0, xmm0, xmm1 ; vmovsd [rsi+0Ch], xmm0 ; ret`
fn pointer_to_the_picture(smaller: f32) -> Vec<u8> {
    [&factor_in_xmm1(smaller)[..], &[0xc5, 0xf8, 0x59, 0xc1, 0xc5, 0xfb, 0x11, 0x46, 0x0c, 0xc3]].concat()
}

/// The pause map's window has the picture's size, so its icons' least scale goes with it: else they stay up to
/// twice their share of a 1920x1080 picture. The other maps' windows do not follow the picture. `least` is the
/// distance to the game's own, from the word at `LEAST_IS_NAMED_AT`. The game writes `xmm1` right after.
fn least_scale_of_icons(smaller: f32, least: [u8; 4]) -> Vec<u8> {
    [
        &[0xc5, 0xfa, 0x10, 0x0d][..], // vmovss xmm1, [least]
        &least,
        &[0x81, 0xb9], // cmp dword [rcx+name], the pause map
        &NAME_OF_A_MAP.to_le_bytes(),
        &THE_PAUSE_MAP.to_le_bytes(),
        &[0x75, 0x08],                         // jne past the next
        &[0xc5, 0xf2, 0x59, 0x0d, 5, 0, 0, 0], // vmulss xmm1, xmm1, [smaller]
        &[0xc5, 0xfa, 0x5f, 0xc1, 0xc3],       // vmaxss xmm0, xmm0, xmm1 ; ret
        &smaller.to_le_bytes(),
    ]
    .concat()
}
const LEAST_IS_NAMED_AT: usize = 4;

/// `made` only for the pause map's names. What draws a map's names keeps itself in `rsi`,
/// which the function that calls the changed one has saved 180h bytes above its stack; the map's name is at +930h.
fn on_the_pause_map(made: &[u8]) -> Vec<u8> {
    [
        &[0x48, 0x8b, 0x8c, 0x24, 0x88, 0x01, 0, 0][..], // mov rcx, [rsp+188h]
        &[0x81, 0xb9, 0x30, 0x09, 0, 0],                 // cmp dword [rcx+930h], the pause map
        &THE_PAUSE_MAP.to_le_bytes(),
        &[0x75, made.len() as u8], // jne past it
        made,
    ]
    .concat()
}

/// `vmulss xmm2, xmm2, [smaller]`, with `smaller` that many bytes behind it.
fn xmm2_smaller(behind: u8) -> [u8; 8] {
    [0xc5, 0xea, 0x59, 0x15, behind, 0, 0, 0]
}

/// The height of a name's letters, to `r8d`.
fn size_of_a_name(smaller: f32) -> Vec<u8> {
    let made = [
        &[0xc4, 0xc1, 0x6a, 0x2a, 0xd0][..], // vcvtsi2ss xmm2, xmm2, r8d
        &xmm2_smaller(4 + 7),
        &[0xc5, 0x7a, 0x2d, 0xc2], // vcvtss2si r8d, xmm2
    ]
    .concat();
    [
        &[0x45, 0x0f, 0xb7, 0x44, 0x24, 0x1e][..], // movzx r8d, word [r12+1Eh]
        &on_the_pause_map(&made),
        &[0x41, 0x80, 0x7c, 0x24, 0x25, 0x00, 0xc3], // cmp byte [r12+25h], 0 ; ret
        &smaller.to_le_bytes(),
    ]
    .concat()
}

/// The space between a name's letters or lines, at `r12 + named`, to `xmm2`.
fn space_in_a_name(smaller: f32, named: u8) -> Vec<u8> {
    let read = [0xc4, 0xc1, 0x7a, 0x10, 0x54, 0x24, named];
    [&read[..], &on_the_pause_map(&xmm2_smaller(1)), &[0xc3], &smaller.to_le_bytes()].concat()
}

/// The width of a name's outline, to `xmm2` as a double.
fn outline_of_a_name(smaller: f32) -> Vec<u8> {
    let read = [0xc5, 0xfa, 0x10, 0x50, 0x10]; // vmovss xmm2, [rax+10h]
    let answer = [0xc5, 0xea, 0x5a, 0xd2, 0xc3]; // vcvtss2sd xmm2, xmm2, xmm2 ; ret
    [&read[..], &on_the_pause_map(&xmm2_smaller(5)), &answer, &smaller.to_le_bytes()].concat()
}

/// The place at `r8` divided by the picture's size, to `rdx`.
fn share_of_the_picture(shown: Size) -> Vec<u8> {
    [
        &[0xb8][..], // mov eax, width
        &(shown.width as f32).to_le_bytes(),
        &[0xc5, 0xf9, 0x6e, 0xc0, 0xb8], // vmovd xmm0, eax ; mov eax, height
        &(shown.height as f32).to_le_bytes(),
        &[0xc4, 0xe3, 0x79, 0x22, 0xc0, 0x01], // vpinsrd xmm0, xmm0, eax, 1
        &[0xc4, 0xc1, 0x7b, 0x10, 0x08],       // vmovsd xmm1, [r8]
        &[0xc5, 0xf0, 0x5e, 0xc0],             // vdivps xmm0, xmm1, xmm0
        &[0xc5, 0xf8, 0x13, 0x02, 0xc3],       // vmovlps [rdx], xmm0 ; ret
    ]
    .concat()
}

/// The place at `rdx` made smaller and `rcx` moved on by 10h, as before; the function handed to
/// follows right behind the 32 bytes.
fn hand_on_smaller(smaller: f32) -> Vec<u8> {
    let place = [0xc5, 0xfb, 0x10, 0x02, 0xc5, 0xf8, 0x59, 0xc1, 0xc5, 0xf8, 0x13, 0x02];
    let mut code = [&factor_in_xmm1(smaller)[..], &place, &[0x48, 0x83, 0xc1, 0x10]].concat();
    code.resize(32, NOTHING);
    code
}

/// No thread of the game runs yet. After an error the game must not be started.
pub fn change() -> Result<(), String> {
    let Some(shown) = settings::shown_size().filter(|shown| shown.width != LAID_OUT.width) else { return Ok(()) };
    let smaller = shown.width as f32 / LAID_OUT.width as f32;
    let (code_at, code) = code_of_the_game().ok_or("the menus: the game's image has no code")?;
    let find = |pattern: &str| {
        Pattern::new(pattern).only_place(code).ok_or_else(|| format!("the menus: {pattern} is not found once in the game's code"))
    };
    let call_to = |place: usize, target: usize| -> Result<Vec<u8>, String> {
        let distance = distance(code_at as usize + place + 1, target).ok_or("the menus: a way is too long")?;
        Ok([&[CALL][..], &distance].concat())
    };
    let near = |made: Vec<u8>| {
        code_near_the_game(made.len(), |_| Some(made)).map(|at| at as usize).ok_or("the menus: there is no memory near the game's code")
    };

    // All is found before anything is written.
    let mut changes = vec![
        (find(WIDTH)?, answers(LAID_OUT.width)),
        (find(HEIGHT)?, answers(LAID_OUT.height)),
        (find(SHARE_OF_THE_PICTURE)?, share_of_the_picture(shown)),
    ];
    // mov dword [rdx], width ; mov dword [r8], height ; ret
    let both = [&[0xc7, 0x02][..], &LAID_OUT.width.to_le_bytes(), &[0x41, 0xc7, 0x00], &LAID_OUT.height.to_le_bytes(), &[0xc3]];
    changes.push((find(BOTH)?, both.concat()));
    for (asks, methods) in MEAN_THE_PICTURE {
        let place = find(asks)?;
        changes.extend(methods.iter().map(|(named, method)| (place + named, vec![*method])));
    }
    for hands_on in HAND_A_PLACE_ON {
        changes.push((find(hands_on)?, hand_on_smaller(smaller)));
    }
    let film = find(A_FILMS_PLACE)?;
    changes.push((film, [call_to(film, near(film_to_the_picture(shown))?)?, vec![NOTHING]].concat()));
    let pointer = find(POINTER_ON_THE_MAP)?;
    changes.push((pointer, call_to(pointer, near(pointer_to_the_picture(smaller))?)?));
    let in_the_world = find(POINTER_IN_THE_WORLD)?;
    const READ: usize = 4;
    const CALLS: usize = 27;
    changes.push((in_the_world + READ, u32::from(POINTERS_SHARE).to_le_bytes().to_vec()));
    changes.push((in_the_world + CALLS, call_to(in_the_world + CALLS, code_at as usize + find(WORLD_BY_SHARE)?)?));
    let icons = find(LEAST_SCALE_OF_ICONS)?;
    // SAFETY: the distance in the instruction found.
    let least = unsafe { named_at(code_at.add(icons + LEAST_IS_NAMED_AT)) };
    let byte_count = least_scale_of_icons(smaller, [0; 4]).len();
    let of_icons = code_near_the_game(byte_count, |at| Some(least_scale_of_icons(smaller, distance(at + LEAST_IS_NAMED_AT, least)?)))
        .ok_or("the menus: there is no memory near the game's code")?;
    // Eight bytes: the call, and `nop dword [rax]`.
    changes.push((icons, [call_to(icons, of_icons as usize)?, vec![0x0f, 0x1f, 0x00]].concat()));
    let name = find(SIZE_OF_A_NAME)?;
    changes.push((name, [call_to(name, near(size_of_a_name(smaller))?)?, vec![NOTHING; 7]].concat()));
    for (space, named) in SPACES_IN_A_NAME {
        let space = find(space)?;
        changes.push((space, [call_to(space, near(space_in_a_name(smaller, named))?)?, vec![NOTHING; 2]].concat()));
    }
    let outline = find(OUTLINE_OF_A_NAME)?;
    changes.push((outline, call_to(outline, near(outline_of_a_name(smaller))?)?));

    for (place, bytes) in changes {
        // SAFETY: a place found in the game's code, with the instructions its pattern says.
        if !unsafe { write(code_at.add(place), &bytes) } {
            return Err("the menus: the game's code cannot be written".into());
        }
    }
    Ok(())
}
