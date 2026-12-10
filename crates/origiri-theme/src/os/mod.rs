//! Reads the OS's own light/dark preference and accent color, so an app
//! can offer a "follow the system" theme choice alongside its own named
//! presets.
//!
//! [`detect`] is a one-shot snapshot taken when called (app startup, or
//! whenever the user picks "System" in a theme picker). [`watch`] follows
//! the OS's changes while the app runs, for an app whose theme follows the
//! system: it is opt-in, and an app that doesn't call it keeps the theme it
//! resolved at startup. An app that shows a system backdrop
//! (`ThemeSettings::backdrop`) must watch: the backdrop's own tint follows
//! the OS regardless, so tokens resolved once would drift away from it.

#[cfg_attr(target_os = "windows", path = "accent/windows.rs")]
#[cfg_attr(target_os = "macos", path = "accent/macos.rs")]
#[cfg_attr(target_os = "linux", path = "accent/linux.rs")]
#[cfg_attr(
    not(any(target_os = "windows", target_os = "macos", target_os = "linux")),
    path = "accent/none.rs"
)]
mod accent;

#[cfg_attr(target_os = "linux", path = "full_palette/linux.rs")]
#[cfg_attr(target_os = "windows", path = "full_palette/windows.rs")]
#[cfg_attr(
    not(any(target_os = "linux", target_os = "windows")),
    path = "full_palette/none.rs"
)]
mod full_palette;

#[cfg_attr(target_os = "windows", path = "watch/windows.rs")]
#[cfg_attr(target_os = "macos", path = "watch/macos.rs")]
#[cfg_attr(target_os = "linux", path = "watch/linux.rs")]
#[cfg_attr(
    not(any(target_os = "windows", target_os = "macos", target_os = "linux")),
    path = "watch/none.rs"
)]
mod watch_impl;

use std::fmt;

use crate::palette::{PalettePreset, RgbColor};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorScheme {
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OsTheme {
    pub color_scheme: ColorScheme,
    /// `None` when the OS has no single accent color set (e.g. macOS's
    /// "Multicolor" option, or a Linux desktop that doesn't implement the
    /// `org.freedesktop.appearance` portal setting).
    pub accent: Option<RgbColor>,
    /// A full base palette (window/base/button/tooltip colors, not just
    /// the accent), when the desktop exposes one -- today, only Linux
    /// via `~/.config/kdeglobals`. `None` everywhere else, and on Linux
    /// when that file is missing or doesn't parse.
    pub full_palette: Option<PalettePreset>,
}

/// Snapshots the OS's current light/dark preference, accent color, and
/// (where available) full base palette. Never fails -- an OS/desktop that
/// doesn't expose one of these just yields `ColorScheme::Light` (matching
/// [`dark_light`]'s own documented fallback for `Mode::Unspecified`)
/// and/or `None`.
pub fn detect() -> OsTheme {
    let color_scheme = match dark_light::detect() {
        Ok(dark_light::Mode::Dark) => ColorScheme::Dark,
        Ok(dark_light::Mode::Light) | Ok(dark_light::Mode::Unspecified) | Err(_) => {
            ColorScheme::Light
        }
    };
    OsTheme {
        color_scheme,
        accent: accent::detect(),
        full_palette: full_palette::detect(color_scheme),
    }
}

/// What a platform watcher calls when something [`detect`] reads may have
/// changed.
type Changed = Box<dyn FnMut() + Send>;

/// Follows the OS theme while it lives; dropping it stops the watching, and
/// `on_change` is not called afterwards.
pub struct Watch {
    _watcher: watch_impl::Watcher,
}

/// Why [`watch`] could not start.
#[derive(Debug)]
pub struct WatchError(String);

impl fmt::Display for WatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for WatchError {}

/// Calls `on_change` with a fresh [`detect`] snapshot each time the OS's
/// light/dark preference, accent color or full palette changes, until the
/// returned [`Watch`] is dropped.
///
/// `on_change` runs on a background thread (an app hands the snapshot to its
/// UI thread itself, e.g. with `slint::invoke_from_event_loop`), and only
/// when the snapshot differs from the previous one. What is watched is what
/// [`detect`] reads: on Windows, registry change notifications; on Linux,
/// the desktop portal's `SettingChanged` signal and `~/.config/kdeglobals`;
/// on macOS, the system's distributed appearance/color notifications.
pub fn watch(on_change: impl Fn(OsTheme) + Send + 'static) -> Result<Watch, WatchError> {
    let mut last = detect();
    let changed: Changed = Box::new(move || {
        let now = detect();
        if now != last {
            last = now;
            on_change(now);
        }
    });
    watch_impl::start(changed).map(|watcher| Watch { _watcher: watcher })
}
