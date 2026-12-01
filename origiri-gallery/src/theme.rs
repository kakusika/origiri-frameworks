// Glue between `origiri-theme`'s resolved tokens and the shared `Tokens`
// global (`@origiri/tokens.slint`) -- ~40 lines of pure Rust-to-Slint
// property pushing, duplicated per app rather than shared since there is
// no other logic worth factoring into a crate over.

use origiri_theme::{ResolvedTheme, Rgba, ThemeSettings};
use slint::{Color, ComponentHandle};

use crate::{AppWindow, Tokens};

pub fn color(rgba: Rgba) -> Color {
    Color::from_argb_u8(rgba.a, rgba.r, rgba.g, rgba.b)
}

fn apply(app: &AppWindow, theme: &ResolvedTheme) {
    let tokens = app.global::<Tokens>();

    origiri::push_color_tokens!(&tokens, theme.colors, color);

    tokens.set_corner_radius(theme.shape.corner_radius_px);
    tokens.set_border_width(theme.shape.border_width_px);

    tokens.set_spacing_small(theme.spacing.small_px);
    tokens.set_spacing_medium(theme.spacing.medium_px);
    tokens.set_spacing_large(theme.spacing.large_px);

    tokens.set_anim_very_short(theme.animation.very_short_ms);
    tokens.set_anim_short(theme.animation.short_ms);
    tokens.set_anim_long(theme.animation.long_ms);
    tokens.set_anim_very_long(theme.animation.very_long_ms);
}

/// The non-color tokens by Slint property name, for name-based consumers
/// (the hyohon specimen theme). Keep in step with `apply` above.
pub fn scalar_tokens(theme: &ResolvedTheme) -> [(&'static str, f32); 9] {
    [
        ("corner-radius", theme.shape.corner_radius_px),
        ("border-width", theme.shape.border_width_px),
        ("spacing-small", theme.spacing.small_px),
        ("spacing-medium", theme.spacing.medium_px),
        ("spacing-large", theme.spacing.large_px),
        ("anim-very-short", theme.animation.very_short_ms as f32),
        ("anim-short", theme.animation.short_ms as f32),
        ("anim-long", theme.animation.long_ms as f32),
        ("anim-very-long", theme.animation.very_long_ms as f32),
    ]
}

pub fn apply_settings(app: &AppWindow, settings: &ThemeSettings) {
    apply(app, &origiri_theme::resolve(settings));
}

/// The gallery default theme.
pub fn apply_default(app: &AppWindow) {
    apply_settings(app, &ThemeSettings::default());
}
