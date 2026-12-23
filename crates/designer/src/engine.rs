//! The interface engine under the application. Everything else names it
//! `gpui`, whichever it is, so what sets one apart from the other is here:
//! where the canvas gets its GPU, where it draws, and how a frame gets into
//! the window.

#[cfg(not(feature = "own-engine"))]
#[path = "engine/gpui.rs"]
mod chosen;
#[cfg(feature = "own-engine")]
#[path = "engine/own.rs"]
mod chosen;

pub use chosen::{
    FONTS_AT_RUN_TIME, Frame, SharedRenderer, Target, files_over, paint, prepare_gpu, register_font,
};
