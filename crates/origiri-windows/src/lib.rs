//! Windows integration shared by origiri apps.
//!
//! Scope: Windows-specific behavior that origiri apps have in common, so each
//! app does not carry its own unsafe Win32 calls for it. Behavior only one app
//! needs (omniput's input capture, say) stays in that app.
//!
//! Each concern is one module behind a Cargo feature of the same name, so an
//! app compiles only what it uses. Modules take windows as
//! [`raw_window_handle::HasWindowHandle`], not as a toolkit type: a Slint
//! window (`slint::Window::window_handle()`, Slint feature
//! `raw-window-handle-06`) and a winit window both qualify. Everything builds
//! on every target; off Windows the functions report that they are
//! unsupported instead of failing to compile, so an app needs no `cfg` of its
//! own around them.
//!
//! - [`backdrop`] (feature `backdrop`): system backdrop materials (Mica,
//!   Acrylic) behind a window, and the light/dark tint they follow.

#[cfg(feature = "backdrop")]
pub mod backdrop;
