//! The console's sound hardware, as the game's own mixer uses it. The mixer itself and the way
//! to the speakers are the game's, through Windows; the hardware only takes work off it:
//! `speech` decodes Opus (`xapu`), `waves` decodes XMA (`AcpHal`), `convolver` adds echoes
//! (`chad`).
#[cfg(any(windows, test))]
mod callers;
#[cfg(windows)]
mod convolver;
#[cfg(any(windows, test))]
mod echo;
pub mod hardware_memory;
#[cfg(windows)]
pub mod sound_thread;
pub mod speech;
#[cfg(windows)]
pub mod speech_edge;
#[cfg(windows)]
mod waves;
pub mod xma_packets;
pub mod xma_voice;
