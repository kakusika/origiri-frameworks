//! A file picker (the replacement for an OS open / save dialog): a headless
//! model plus Slint components (`@origiri-explorer/file_picker.slint`).
//!
//! Like `origiri-overlay`, this crate has no `slint` dependency and does not
//! run `slint-build`: Slint's generated types belong to the consuming
//! application's compilation unit. `build.rs` exports `ui/` via
//! `links = "origiri_explorer"` (`DEP_ORIGIRI_EXPLORER_UI_DIR`), which
//! `origiri-build::configure()` registers as the `@origiri-explorer` import
//! library path.

/// Absolute path to this crate's Slint UI library directory (`@origiri-explorer`).
pub const UI_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/ui");

pub mod filter;
pub mod fs;
pub mod nav;
pub mod picker;
pub mod places;
pub mod tree;

pub use filter::Filter;
pub use fs::{DirSource, Entry, StdFs};
pub use nav::{Navigator, Segment};
pub use picker::{
    FilePicker, Outcome, PickerMode, Reject, ViewMode, format_modified, format_size, normalize,
};
pub use places::{Place, PlaceGroup, storage_places};
pub use tree::{ExplorerTree, TreeRow};
