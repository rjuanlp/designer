//! Designer document sessions.
//!
//! [`Session`] owns an open document: it commits transactions, keeps the
//! undo/redo history and knows the file of the document. [`dsg`] reads and
//! writes `.dsg` files. [`import`] handles Figma files: `.fig` and
//! structured JSON.
//! There is no UI or GPU dependency.
//!
//! [`preferences`] stores user preferences and [`recovery`] keeps snapshots of
//! unsaved documents including image assets. Text/image rendering is pending. `bridge` contains the
//! revision-checked session protocol used by the Windows GUI/MCP IPC.

pub mod arrangement;
pub mod bridge;
pub mod crash;
pub mod dsg;
pub mod export;
mod figma_fig;
mod figma_gradient;
mod figma_kiwi;
mod figma_path;
pub mod font_catalog;
pub mod identity;
pub mod images;
pub mod import;
pub mod language;
pub mod preferences;

pub mod recovery;
mod session;
pub mod workspaces;

pub use dsg::DsgError;
pub use session::{MAX_HISTORY, Session, TextMeasurer};
