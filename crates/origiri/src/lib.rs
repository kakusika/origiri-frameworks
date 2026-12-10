//! Slint-side widgets and build-time wiring (`ui/*.slint`, `build.rs`'s
//! `UI_DIR`). The pane tree/layout/drag-drop logic lives in `origiri-panes`
//! (toolkit-independent, no Slint dependency) -- a consuming app depends on
//! both crates directly and assembles them itself; this crate only
//! supplies the Slint widgets (`PaneHost`, `PaneManager`, ...), which take
//! plain Slint structs and have no Rust-level dependency on
//! `origiri-panes`.

/// Absolute path to this crate's Slint UI library directory (`@origiri`).
pub const UI_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/ui");

/// The single list of color tokens: each `Tokens` setter and the
/// `origiri_theme::ColorTokens` field it takes. Keep it in step with
/// `ui/tokens.slint`. The Slint property name is the setter name without
/// `set_` and with `_` as `-` (the inverse of Slint's own naming rule).
///
/// Invokes `$crate::$callback! { $($prefix)* ; <entries> }`; consumers use
/// [`push_color_tokens!`] or [`color_tokens_by_name!`] instead.
#[doc(hidden)]
#[macro_export]
macro_rules! color_token_table {
    ($callback:ident { $($prefix:tt)* }) => {
        $crate::$callback! { $($prefix)* ;
            set_background => background;
            set_window_background => window_background;
            set_surface => surface;
            set_surface_raised => surface_raised;
            set_layer => layer;
            set_accent => accent;
            set_text_on_accent => text_on_accent;
            set_text_on_destructive => text_on_destructive;
            set_text_primary => text_primary;
            set_destructive => destructive;
            set_accent_hover => accent_hover;
            set_accent_pressed => accent_pressed;
            set_destructive_hover => destructive_hover;
            set_destructive_pressed => destructive_pressed;
            set_success => success;
            set_warning => warning;

            set_border => on_background.border;
            set_divider => on_background.divider;
            set_hover => on_background.hover;
            set_pressed => on_background.pressed;
            set_selected => on_background.selected;
            set_text_secondary => on_background.text_secondary;
            set_text_disabled => on_background.text_disabled;
            set_accent_soft => on_background.accent_soft;
            set_accent_strong => on_background.accent_strong;
            set_border_hover => on_background.border_hover;
            set_destructive_soft => on_background.destructive_soft;
            set_destructive_border => on_background.destructive_border;
            set_success_soft => on_background.success_soft;
            set_success_border => on_background.success_border;

            set_border_on_surface => on_surface.border;
            set_divider_on_surface => on_surface.divider;
            set_hover_on_surface => on_surface.hover;
            set_pressed_on_surface => on_surface.pressed;
            set_selected_on_surface => on_surface.selected;
            set_text_secondary_on_surface => on_surface.text_secondary;
            set_text_disabled_on_surface => on_surface.text_disabled;
            set_accent_soft_on_surface => on_surface.accent_soft;
            set_accent_strong_on_surface => on_surface.accent_strong;
            set_border_hover_on_surface => on_surface.border_hover;
            set_destructive_soft_on_surface => on_surface.destructive_soft;
            set_destructive_border_on_surface => on_surface.destructive_border;
            set_success_soft_on_surface => on_surface.success_soft;
            set_success_border_on_surface => on_surface.success_border;

            set_border_on_raised => on_raised.border;
            set_divider_on_raised => on_raised.divider;
            set_hover_on_raised => on_raised.hover;
            set_pressed_on_raised => on_raised.pressed;
            set_selected_on_raised => on_raised.selected;
            set_text_secondary_on_raised => on_raised.text_secondary;
            set_text_disabled_on_raised => on_raised.text_disabled;
            set_accent_soft_on_raised => on_raised.accent_soft;
            set_accent_strong_on_raised => on_raised.accent_strong;
            set_border_hover_on_raised => on_raised.border_hover;
            set_destructive_soft_on_raised => on_raised.destructive_soft;
            set_destructive_border_on_raised => on_raised.destructive_border;
            set_success_soft_on_raised => on_raised.success_soft;
            set_success_border_on_raised => on_raised.success_border;
        }
    };
}

/// Pushes every color of an `origiri_theme::ColorTokens` onto an app's
/// generated `Tokens` global. The global's setters are generated per app
/// (`slint::include_modules!`), so this expands at the call site:
///
/// ```ignore
/// origiri::push_color_tokens!(app.global::<Tokens>(), theme.colors, color);
/// ```
///
/// where `color` turns an `origiri_theme::Rgba` into a `slint::Color`.
#[macro_export]
macro_rules! push_color_tokens {
    ($tokens:expr, $colors:expr, $color:expr) => {
        $crate::color_token_table!(__push_color_tokens { ($tokens) ($colors) ($color) })
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __push_color_tokens {
    (($tokens:expr) ($colors:expr) ($color:expr) ; $($setter:ident => $($field:ident).+ ;)*) => {{
        let tokens = $tokens;
        let c = &$colors;
        $( tokens.$setter($color(c.$($field).+)); )*
    }};
}

/// Every color of an `origiri_theme::ColorTokens` as
/// `[(slint_property_name, value); N]`, for name-based consumers such as
/// `slint-interpreter` (`set_global_property("Tokens", name, ...)`).
///
/// ```ignore
/// for (name, rgba) in origiri::color_tokens_by_name!(theme.colors) { /* ... */ }
/// ```
#[macro_export]
macro_rules! color_tokens_by_name {
    ($colors:expr) => {
        $crate::color_token_table!(__color_tokens_by_name { ($colors) })
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __color_tokens_by_name {
    (($colors:expr) ; $($setter:ident => $($field:ident).+ ;)*) => {{
        let c = &$colors;
        [$( ($crate::slint_property_name(stringify!($setter)), c.$($field).+) ),*]
    }};
}

/// Maps a generated setter name (`set_text_on_accent`) to its Slint
/// property name (`text-on-accent`).
#[doc(hidden)]
pub fn slint_property_name(setter: &str) -> String {
    setter
        .strip_prefix("set_")
        .unwrap_or(setter)
        .replace('_', "-")
}
