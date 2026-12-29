//! The host of the game on macOS. `DESIGN.md` says what each module is for.
pub mod audio;
pub mod calls;
pub mod files;
pub mod graphics;
pub mod input;
pub mod instructions;
pub mod memory;
pub mod patterns;
pub mod prompts;
pub mod refusals;
pub mod xbox_system;
pub mod saves;
pub mod settings;
pub mod shader_conversion;
mod wide_range;

#[cfg_attr(target_os = "macos", path = "native_here.rs")]
mod native;
#[cfg(windows)]
mod start;
