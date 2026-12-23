//! What Designer asks of Windows directly: writing video with Media
//! Foundation, the clock, the memory in use, the pointer, and the characters
//! that arrive without a key.
//!
//! It is the only crate with `unsafe` code. On other platforms it is empty.

#[cfg(windows)]
mod system;
#[cfg(windows)]
mod video;

#[cfg(all(windows, feature = "winit"))]
pub use system::hear_characters;
#[cfg(windows)]
pub use system::{animations_enabled, cursor_position, local_time, memory_in_use, uptime};
#[cfg(windows)]
pub use video::Mp4;
