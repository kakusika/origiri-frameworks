//! Pure OS-independent radial menu polar geometry, hit-testing, SVG wedge path
//! generation, and Slint radial menu component (`@origiri-overlay/radial_menu.slint`).
//!
//! Following the same pattern as `origiri-keyboard`, this crate has no `slint`
//! dependency and does not run `slint-build` itself: Slint's generated types
//! belong to the consuming application's compilation unit. Instead, `build.rs`
//! exports `ui/` via `links = "origiri_overlay"` (`DEP_ORIGIRI_OVERLAY_UI_DIR`),
//! which `origiri-build::configure()` registers as the `@origiri-overlay`
//! import library path.

pub mod radial;

pub use radial::{DEFAULT_COMPACT_LABEL_THRESHOLD, RADIAL_WINDOW_MARGIN, RadialGeometry};
