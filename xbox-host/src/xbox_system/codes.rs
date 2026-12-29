//! The result codes the runtime gives, from Microsoft's public headers.

pub type Code = i32;

pub const DONE: Code = 0;
pub const PENDING: Code = 0x8000_000A_u32 as i32;
pub const NO_SUCH_INTERFACE: Code = 0x8000_4002_u32 as i32;
pub const ABORTED: Code = 0x8000_4004_u32 as i32;
pub const UNEXPECTED: Code = 0x8000_FFFF_u32 as i32;
pub const OUT_OF_MEMORY: Code = 0x8007_000E_u32 as i32;
pub const WRONG_ARGUMENT: Code = 0x8007_0057_u32 as i32;
pub const NOT_SUPPORTED: Code = 0x8007_0032_u32 as i32;
pub const BUFFER_TOO_SMALL: Code = 0x8007_007A_u32 as i32;
pub const NO_CONNECTION: Code = 0x8007_2EFD_u32 as i32;
pub const NO_SUCH_USER: Code = 0x8924_5104_u32 as i32;
/// `LICENSE_E_...` of a product the user has no licence for.
pub const NO_LICENCE: Code = 0x803F_9006_u32 as i32;
