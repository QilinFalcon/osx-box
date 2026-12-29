//! The imports of the graphics that need no device.
use std::ffi::c_void;

#[link(name = "d3d12_xs", kind = "raw-dylib")]
unsafe extern "system" {
    fn D3D12SerializeVersionedRootSignature(description: *const c_void, serialised: *mut *mut Blob, error: *mut *mut Blob) -> i32;
}

/// The public table of an `ID3DBlob`.
#[repr(C)]
struct Methods {
    query_interface: usize,
    add_reference: usize,
    release: unsafe extern "system" fn(*mut Blob) -> u32,
    pointer: unsafe extern "system" fn(*mut Blob) -> *const [u8; 4],
    byte_count: unsafe extern "system" fn(*mut Blob) -> usize,
}
#[repr(C)]
struct Blob {
    methods: *const Methods,
}

type Computer = *const *const usize;

#[link(name = "xg_xs", kind = "raw-dylib")]
unsafe extern "system" {
    fn XGCreateTextureComputer(description: *const u32, out: *mut Computer) -> i32;
    fn XGSuggestSwizzleMode(description: *const u32, flags: u32, out: *mut u32) -> i32;
}

/// A texture of 256 by 256 texels of four bytes in tiles of 128 by 128, and its last texel.
fn texture_computer() -> bool {
    type CopyIn = unsafe extern "system" fn(Computer, *mut u32, u32, u32, *const u32, u32, u32) -> i32;
    type Tiles = unsafe extern "system" fn(Computer, *mut u32, *mut [u32; 3], *mut [u32; 3], *mut u32, u32, *mut [u32; 3]);
    type Release = unsafe extern "system" fn(Computer) -> u32;
    type OffsetOf = unsafe extern "system" fn(Computer, u32, u32, u64, u32, u32, u32, *mut u32) -> u64;
    type CopyOut = unsafe extern "system" fn(Computer, *mut u32, u32, u32, u32, *const u32, u32, u32) -> i32;
    let mut description = [3, 0, 0, 0, 256, 0, 256, 1 | 1 << 16, 28, 1, 0, 0, 0, 0];
    let (mut suggested, mut computer) = (0, std::ptr::null());
    let rows: Vec<u32> = (0..256 * 256).collect();
    let mut memory = vec![0; rows.len()];
    let (mut count, mut shared, mut shape, mut room, mut tiles) = (0, [0; 3], [0; 3], 1, [0; 3]);
    // SAFETY: the calls of the game's own, with room for what they answer.
    unsafe {
        let is_suggested = XGSuggestSwizzleMode(description.as_ptr(), 0, &mut suggested) == 0;
        description[11] = 0x109;
        if !is_suggested || XGCreateTextureComputer(description.as_ptr(), &mut computer) != 0 {
            return false;
        }
        let method = |offset: usize| (*computer).byte_add(offset).read();
        let is_copied =
            std::mem::transmute::<usize, CopyIn>(method(0x40))(computer, memory.as_mut_ptr(), 0, 0, rows.as_ptr(), 1024, 0) == 0;
        std::mem::transmute::<usize, Tiles>(method(0x50))(computer, &mut count, &mut shared, &mut shape, &mut room, 0, &mut tiles);
        let of_a_texel = std::mem::transmute::<usize, OffsetOf>(method(0x30))(computer, 0, 0, 200, 77, 0, 0, std::ptr::null_mut());
        let mut read = vec![0; rows.len()];
        let copy_out = std::mem::transmute::<usize, CopyOut>(method(0x48));
        let is_read = copy_out(computer, read.as_mut_ptr(), 0, 0, 0, memory.as_ptr(), 1024, 0) == 0 && read == rows;
        std::mem::transmute::<usize, Release>(method(0x8))(computer);
        is_copied
            && is_read
            && memory.get(of_a_texel as usize / 4) == Some(&(77 * 256 + 200))
            && suggested == 0x105
            && memory.last() == rows.last()
            && memory[1] == 1
            && (count, shape, tiles) == (4, [128, 128, 1], [2, 2 | 1 << 16, 0])
    }
}

/// A volume of one texel, which the game fills without a look at whether it was laid out.
fn smallest_volume() -> bool {
    type CopyIn = unsafe extern "system" fn(Computer, *mut u32, u32, u32, *const u32, u32, u32) -> i32;
    type Release = unsafe extern "system" fn(Computer) -> u32;
    let description = [4, 0, 0, 0, 1, 0, 1, 1 | 1 << 16, 28, 1, 0, 0x105, 0, 0];
    let mut computer = std::ptr::null();
    let (texel, mut memory) = (0x1234_5678, vec![0; 0x1_0000 / 4]);
    // SAFETY: the calls of the game's own, with a whole block of memory for the volume.
    unsafe {
        if XGCreateTextureComputer(description.as_ptr(), &mut computer) != 0 {
            return false;
        }
        let method = |offset: usize| (*computer).byte_add(offset).read();
        let is_copied = std::mem::transmute::<usize, CopyIn>(method(0x40))(computer, memory.as_mut_ptr(), 0, 0, &texel, 4, 4) == 0;
        std::mem::transmute::<usize, Release>(method(0x8))(computer);
        is_copied && memory[0] == texel
    }
}

pub fn checks() -> [(&'static str, bool); 3] {
    let (mut blob, mut error) = (std::ptr::null_mut(), std::ptr::null_mut());
    // SAFETY: the calls of the public headers, as the game makes them.
    unsafe {
        let is_made = D3D12SerializeVersionedRootSignature(std::ptr::null(), &mut blob, &mut error) == 0 && error.is_null();
        let holds = is_made && {
            let methods = &*(*blob).methods;
            (methods.byte_count)(blob) == 32 && *(methods.pointer)(blob) == *b"DXBC" && (methods.release)(blob) == 0
        };
        [
            ("a root signature is a container the game can look into", holds),
            ("rows go into a texture of tiles and out again, and one texel is found", texture_computer()),
            ("a volume of one texel is laid out and filled", smallest_volume()),
        ]
    }
}
