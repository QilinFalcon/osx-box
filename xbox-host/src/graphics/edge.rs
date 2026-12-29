//! The imports of the console's graphics that the layer answers, bound to its functions: the
//! device, and the builder of ray structures.
//!
//! A serialised root signature is answered here. The game hands its bytes to the layer's
//! device alone, which keeps the object and never reads them, or looks in them for a part
//! only its shader compiler writes and finds none: so the answer is a container of no parts.
use graphics_layer::platform::device_object::{self, InterfaceName};
use graphics_layer::platform::virtual_memory;
use graphics_layer::rays::live::BUILDER_CALLS;
use std::ffi::c_void;
use windows::Win32::Graphics::Direct3D::{ID3DBlob, ID3DBlob_Impl};
use windows::core::implement;

/// # Safety
/// As `device_object::create` says.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn D3D12XboxCreateDevice(
    adapter: *const c_void,
    parameters: *const u32,
    interface_name: *const InterfaceName,
    out: *mut *mut c_void,
) -> i32 {
    // SAFETY: as the caller says.
    unsafe { device_object::create(adapter, parameters, interface_name, out) }
}

/// # Safety
/// As `virtual_memory::configure_virtual_memory` says.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn D3D12ConfigureVirtualMemoryX(configuration: *mut c_void) -> i32 {
    // SAFETY: as the caller says.
    unsafe { virtual_memory::configure_virtual_memory(configuration.cast()) }
}

const HEADER_WORDS: usize = 8;

/// The header of a shader container, without a digest, for no part.
static CONTAINER_OF_NO_PARTS: [u32; HEADER_WORDS] =
    [u32::from_le_bytes(*b"DXBC"), 0, 0, 0, 0, 1, (HEADER_WORDS * size_of::<u32>()) as u32, 0];

#[implement(ID3DBlob)]
struct NoParts;

impl ID3DBlob_Impl for NoParts_Impl {
    fn GetBufferPointer(&self) -> *mut c_void {
        (&raw const CONTAINER_OF_NO_PARTS).cast_mut().cast()
    }

    fn GetBufferSize(&self) -> usize {
        size_of_val(&CONTAINER_OF_NO_PARTS)
    }
}

/// # Safety
/// `serialised` and `error` are writable or null.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn D3D12SerializeVersionedRootSignature(
    _description: *const c_void,
    serialised: *mut Option<ID3DBlob>,
    error: *mut Option<ID3DBlob>,
) -> i32 {
    // SAFETY: as the caller says.
    unsafe {
        if !error.is_null() {
            error.write(None);
        }
        if !serialised.is_null() {
            serialised.write(Some(NoParts.into()));
        }
    }
    0
}

/// The builder is 24 bytes of the game's that nobody but the builder reads. Ours has nothing
/// to keep in them.
#[unsafe(no_mangle)]
pub extern "system" fn MakeRayBuilder(builder: *mut c_void, _device: *const c_void, _: bool) -> *mut c_void {
    builder
}

#[unsafe(no_mangle)]
pub extern "system" fn EndRayBuilder(_builder: *mut c_void) {}

/// How the console's builder sorts is its own matter.
#[unsafe(no_mangle)]
pub extern "system" fn ChooseSortKeysOfRayBuilder(_builder: *mut c_void, _are_long: bool) {}

/// # Safety
/// `sizes` has room for the three.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SizesOfARayStructure(_builder: *const c_void, inputs: u64, _stream: *const c_void, sizes: *mut [u64; 3]) {
    // SAFETY: as the caller says.
    unsafe { sizes.write((BUILDER_CALLS.sizes)(inputs)) }
}

#[unsafe(no_mangle)]
pub extern "system" fn BuildRayStructures(_builder: *const c_void, list: u64, count: u32, descriptions: u64) {
    (BUILDER_CALLS.build)(list, count, descriptions);
}

#[unsafe(no_mangle)]
pub extern "system" fn RehydrateRayStructures(_builder: *const c_void, list: u64, count: u32, descriptions: u64, _: *const u64) -> i32 {
    (BUILDER_CALLS.rehydrate)(list, count, descriptions);
    0
}

#[unsafe(no_mangle)]
pub extern "system" fn CopyRayStructure(_builder: *const c_void, list: u64, target: u64, source: u64, mode: u32) {
    (BUILDER_CALLS.copy)(list, target, source, mode);
}
