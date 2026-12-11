//! Resolves a [`ThemeSettings`] into concrete design tokens (colors, shape,
//! spacing, animation durations). The values mirror `ui/tokens.slint`'s
//! `Tokens` global in `origiri-slint` 1:1 -- keep both in sync by hand if
//! either changes.

use crate::palette::{self, RgbColor, contrast_ratio};
use crate::settings::{AnimationSpeed, BorderWidth, CornerRadius, ThemeSettings};

/// 8-bit RGBA, straight (not premultiplied) alpha, as Slint's `Color`.
///
/// Every token is opaque (`a: 255`) unless [`ThemeSettings::backdrop`] is
/// set: a translucent color changes with whatever is drawn under it, so each
/// ground gets its own pre-blended set instead (see [`GroundTokens`]). With a
/// backdrop the background ground is no longer a known color, so
/// `window_background` and the washes in `on_background` turn translucent
/// (see [`resolve`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn opaque(rgb: RgbColor) -> Self {
        Self {
            r: rgb.r,
            g: rgb.g,
            b: rgb.b,
            a: 255,
        }
    }
}

/// Pre-composites `fg` over `bg` at `alpha`, returning an opaque result --
/// ported from `Theme.qml`'s `opaqueBlend()`.
fn opaque_blend(fg: RgbColor, bg: RgbColor, alpha: f32) -> RgbColor {
    let mix = |f: u8, b: u8| -> u8 { (f as f32 * alpha + b as f32 * (1.0 - alpha)).round() as u8 };
    RgbColor::new(mix(fg.r, bg.r), mix(fg.g, bg.g), mix(fg.b, bg.b))
}

/// `fg` blended over `ground`, starting at `alpha` and raised until it
/// reaches `min_ratio` against every one of `backings` (or is `fg` itself).
/// So a quiet text color stays as quiet as the palette allows, but never
/// below the floor on any of the colors it is drawn over.
fn blend_with_contrast(
    fg: RgbColor,
    ground: RgbColor,
    backings: &[RgbColor],
    alpha: f32,
    min_ratio: f32,
) -> RgbColor {
    let mut a = alpha;
    loop {
        let c = opaque_blend(fg, ground, a);
        if a >= 1.0
            || backings
                .iter()
                .all(|&bg| contrast_ratio(c, bg) >= min_ratio)
        {
            return c;
        }
        a = (a + 0.02).min(1.0);
    }
}

/// Contrast floors for the quiet text colors: WCAG AA for body text, and
/// the 3:1 that AA asks of disabled/incidental UI.
pub const TEXT_SECONDARY_MIN_CONTRAST: f32 = 4.5;
pub const TEXT_DISABLED_MIN_CONTRAST: f32 = 3.0;

/// Mirrors `ui/tokens.slint`'s `Tokens` global 1:1, extended with M3 semantic roles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorTokens {
    // === Material 3 Semantic Roles ===
    pub primary: Rgba,
    pub on_primary: Rgba,
    pub primary_container: Rgba,
    pub on_primary_container: Rgba,

    pub secondary: Rgba,
    pub on_secondary: Rgba,
    pub secondary_container: Rgba,
    pub on_secondary_container: Rgba,

    pub tertiary: Rgba,
    pub on_tertiary: Rgba,
    pub tertiary_container: Rgba,
    pub on_tertiary_container: Rgba,

    pub error: Rgba,
    pub on_error: Rgba,
    pub error_container: Rgba,
    pub on_error_container: Rgba,

    pub surface_container_lowest: Rgba,
    pub surface_container_low: Rgba,
    pub surface_container: Rgba,
    pub surface_container_high: Rgba,
    pub surface_container_highest: Rgba,

    pub on_surface_variant: Rgba,
    pub outline: Rgba,
    pub outline_variant: Rgba,

    // === Origiri Desktop & Slint Roles ===
    /// The background ground's color. Always opaque: popups, dialogs and
    /// disabled fills that sit on top of other content paint with it too.
    pub background: Rgba,
    /// What the window's own ground (its root, and the shell regions that are
    /// the background ground) paints: `background`, or fully transparent while
    /// [`ThemeSettings::backdrop`] is set.
    pub window_background: Rgba,
    pub surface: Rgba,
    pub surface_raised: Rgba,
    /// An in-window layer on the window's ground (a card, a section): the
    /// `surface` color, or with [`ThemeSettings::backdrop`] its translucent
    /// equivalent over `background`, so the backdrop tints it. Floating
    /// things (menus, popups, dialogs, toasts) stay on the opaque `surface` /
    /// `surface_raised`: they sit over content, not over the backdrop. Both
    /// use `on_surface` for what is drawn on them.
    pub layer: Rgba,
    pub accent: Rgba,
    /// Text drawn on a solid `accent` / `destructive` fill.
    pub text_on_accent: Rgba,
    pub text_on_destructive: Rgba,
    pub text_primary: Rgba,
    pub destructive: Rgba,
    /// A solid `accent` fill under the pointer / pressed.
    pub accent_hover: Rgba,
    pub accent_pressed: Rgba,
    pub destructive_hover: Rgba,
    pub destructive_pressed: Rgba,
    /// Positive state (a connected radio, a "done" badge).
    pub success: Rgba,
    /// Cautionary state (a busy status, a warning toast).
    pub warning: Rgba,
    /// What to draw on `background` (the content area).
    pub on_background: GroundTokens,
    /// What to draw on `surface` (the chrome).
    pub on_surface: GroundTokens,
    /// What to draw on `surface_raised`.
    pub on_raised: GroundTokens,
}

/// The colors that are drawn on top of one solid ground, each already
/// blended against that ground. A view picks the set for the ground it
/// sits on instead of tinting a color at the point of use.
///
/// With [`ThemeSettings::backdrop`], `on_background`'s washes are instead the
/// translucent colors that blend to the same result over the solid
/// `background`; its text colors stay opaque.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroundTokens {
    pub border: Rgba,
    pub divider: Rgba,
    pub hover: Rgba,
    pub pressed: Rgba,
    /// A selected row/tile.
    pub selected: Rgba,
    pub text_secondary: Rgba,
    pub text_disabled: Rgba,
    /// A light wash of the accent (a selected day, a text selection).
    pub accent_soft: Rgba,
    /// A heavier wash of the accent (a marker, a highlighted range).
    pub accent_strong: Rgba,
    /// A border under the pointer (stronger than `border`).
    pub border_hover: Rgba,
    /// Washes of the destructive / success colors (an error banner, a badge).
    pub destructive_soft: Rgba,
    pub destructive_border: Rgba,
    pub success_soft: Rgba,
    pub success_border: Rgba,
}

impl ColorTokens {
    /// Every color under its path in `ui/tokens.slint`'s `Tokens`: a color
    /// property (`text-primary`) or a field of a ground's `GroundColors`
    /// property (`on-surface.hover`).
    pub fn slint_properties(&self) -> Vec<(String, Rgba)> {
        let mut out: Vec<(String, Rgba)> = vec![
            ("background".into(), self.background),
            ("window-background".into(), self.window_background),
            ("surface".into(), self.surface),
            ("surface-raised".into(), self.surface_raised),
            ("layer".into(), self.layer),
            ("accent".into(), self.accent),
            ("text-on-accent".into(), self.text_on_accent),
            ("text-on-destructive".into(), self.text_on_destructive),
            ("text-primary".into(), self.text_primary),
            ("destructive".into(), self.destructive),
            ("accent-hover".into(), self.accent_hover),
            ("accent-pressed".into(), self.accent_pressed),
            ("destructive-hover".into(), self.destructive_hover),
            ("destructive-pressed".into(), self.destructive_pressed),
            ("success".into(), self.success),
            ("warning".into(), self.warning),
        ];
        for (ground, g) in [
            ("on-background", &self.on_background),
            ("on-surface", &self.on_surface),
            ("on-raised", &self.on_raised),
        ] {
            for (name, color) in [
                ("border", g.border),
                ("border-hover", g.border_hover),
                ("divider", g.divider),
                ("hover", g.hover),
                ("pressed", g.pressed),
                ("selected", g.selected),
                ("text-secondary", g.text_secondary),
                ("text-disabled", g.text_disabled),
                ("accent-soft", g.accent_soft),
                ("accent-strong", g.accent_strong),
                ("destructive-soft", g.destructive_soft),
                ("destructive-border", g.destructive_border),
                ("success-soft", g.success_soft),
                ("success-border", g.success_border),
            ] {
                out.push((format!("{ground}.{name}"), color));
            }
        }
        out
    }
}

/// A fixed semantic constant (`Theme.qml`'s `negativeTextColor`)
/// -- not persisted/customizable, matches upstream: it's a hardcoded
/// constant there too, independent of the active scheme/accent.
const DESTRUCTIVE: RgbColor = RgbColor::new(0xda, 0x44, 0x53);
/// Likewise fixed: the "positive" green (`#10b981`, emerald-500).
const SUCCESS: RgbColor = RgbColor::new(0x10, 0xb9, 0x81);
const WARNING: RgbColor = RgbColor::new(0xf5, 0x9e, 0x0b);

const WHITE: RgbColor = RgbColor::new(0xff, 0xff, 0xff);
const BLACK: RgbColor = RgbColor::new(0x00, 0x00, 0x00);

fn ground_tokens(ground: RgbColor, text: RgbColor, accent: RgbColor) -> GroundTokens {
    let o = Rgba::opaque;
    // Quiet text is drawn over the ground and over what it turns into under
    // the pointer / when selected.
    let hover = opaque_blend(accent, ground, 0.15);
    let selected = opaque_blend(accent, ground, 0.25);
    let backings = [ground, hover, selected];
    GroundTokens {
        // Low alphas on purpose: blending even moderately toward `text` (near-white on a dark
        // ground) swings lightness far more than it looks like it should once the ground itself
        // is very dark -- a resting border/divider should read as a quiet edge of the surface,
        // not a bright line sitting on top of it (see mumeum's 2026-10-10 report, "Blenderと比べ
        // ると配色がキモい"). `border-hover` stays clearly stronger for pointer affordance.
        border: o(opaque_blend(text, ground, 0.12)),
        divider: o(opaque_blend(text, ground, 0.2)),
        hover: o(hover),
        pressed: o(opaque_blend(accent, ground, 0.5)),
        selected: o(selected),
        text_secondary: o(blend_with_contrast(
            text,
            ground,
            &backings,
            0.65,
            TEXT_SECONDARY_MIN_CONTRAST,
        )),
        text_disabled: o(blend_with_contrast(
            text,
            ground,
            &backings,
            0.45,
            TEXT_DISABLED_MIN_CONTRAST,
        )),
        accent_soft: o(opaque_blend(accent, ground, 0.35)),
        accent_strong: o(opaque_blend(accent, ground, 0.6)),
        border_hover: o(opaque_blend(text, ground, 0.32)),
        destructive_soft: o(opaque_blend(DESTRUCTIVE, ground, 0.2)),
        destructive_border: o(opaque_blend(DESTRUCTIVE, ground, 0.5)),
        success_soft: o(opaque_blend(SUCCESS, ground, 0.2)),
        success_border: o(opaque_blend(SUCCESS, ground, 0.5)),
    }
}

/// Derives every `ColorTokens` field from one composed palette:
/// - `background` = the view/content color set's background (`base`).
/// - `surface`/`surface-raised` = the header/chrome color set's background
///   (`button`) / the `light` role (a bevel-highlight shade).
/// - Everything drawn over a ground is blended against that ground, once
///   per ground (`on_background`, `on_surface`, `on_raised`), all opaque.
fn resolve_colors(preset: palette::PalettePreset, accent: RgbColor) -> ColorTokens {
    let composed = palette::compose_palette(preset, accent);
    let bg_text = if contrast_ratio(composed.base, composed.text) >= 4.5 {
        composed.text
    } else {
        palette::contrasting_text_color(composed.base)
    };
    let surf_text = if contrast_ratio(composed.button, composed.button_text) >= 4.5 {
        composed.button_text
    } else {
        composed.text
    };
    let raised_text = if contrast_ratio(composed.light, composed.button_text) >= 4.5 {
        composed.button_text
    } else {
        composed.text
    };
    let on_bg = ground_tokens(composed.base, bg_text, composed.highlight);
    let on_surf = ground_tokens(composed.button, surf_text, composed.highlight);
    let on_raised = ground_tokens(composed.light, raised_text, composed.highlight);

    let primary = Rgba::opaque(composed.highlight);
    let on_primary = Rgba::opaque(composed.highlighted_text);
    let primary_container = Rgba::opaque(opaque_blend(composed.highlight, composed.base, 0.25));
    let on_primary_container = Rgba::opaque(composed.text);

    let secondary = Rgba::opaque(composed.highlight);
    let on_secondary = Rgba::opaque(composed.highlighted_text);
    let secondary_container = Rgba::opaque(opaque_blend(composed.highlight, composed.button, 0.15));
    let on_secondary_container = Rgba::opaque(composed.text);

    let tertiary = Rgba::opaque(opaque_blend(composed.highlight, composed.text, 0.4));
    let on_tertiary = Rgba::opaque(composed.highlighted_text);
    let tertiary_container = Rgba::opaque(opaque_blend(composed.highlight, composed.base, 0.15));
    let on_tertiary_container = Rgba::opaque(composed.text);

    let error = Rgba::opaque(DESTRUCTIVE);
    let on_error = Rgba::opaque(palette::contrasting_text_color(DESTRUCTIVE));
    let error_container = Rgba::opaque(opaque_blend(DESTRUCTIVE, composed.base, 0.2));
    let on_error_container = Rgba::opaque(DESTRUCTIVE);

    let surface_container_lowest = Rgba::opaque(composed.base);
    let surface_container_low = Rgba::opaque(composed.base);
    let surface_container = Rgba::opaque(composed.button);
    let surface_container_high = Rgba::opaque(composed.light);
    let surface_container_highest = Rgba::opaque(composed.light);

    let on_surface_variant = on_bg.text_secondary;
    let outline = on_bg.border;
    let outline_variant = on_bg.divider;

    ColorTokens {
        primary,
        on_primary,
        primary_container,
        on_primary_container,

        secondary,
        on_secondary,
        secondary_container,
        on_secondary_container,

        tertiary,
        on_tertiary,
        tertiary_container,
        on_tertiary_container,

        error,
        on_error,
        error_container,
        on_error_container,

        surface_container_lowest,
        surface_container_low,
        surface_container,
        surface_container_high,
        surface_container_highest,

        on_surface_variant,
        outline,
        outline_variant,

        background: Rgba::opaque(composed.base),
        window_background: Rgba::opaque(composed.base),
        surface: Rgba::opaque(composed.button),
        surface_raised: Rgba::opaque(composed.light),
        layer: Rgba::opaque(composed.button),
        accent: Rgba::opaque(composed.highlight),
        text_on_accent: Rgba::opaque(composed.highlighted_text),
        text_on_destructive: Rgba::opaque(palette::contrasting_text_color(DESTRUCTIVE)),
        text_primary: Rgba::opaque(composed.text),
        destructive: Rgba::opaque(DESTRUCTIVE),
        accent_hover: Rgba::opaque(opaque_blend(WHITE, composed.highlight, 0.12)),
        accent_pressed: Rgba::opaque(opaque_blend(BLACK, composed.highlight, 0.2)),
        destructive_hover: Rgba::opaque(opaque_blend(WHITE, DESTRUCTIVE, 0.12)),
        destructive_pressed: Rgba::opaque(opaque_blend(BLACK, DESTRUCTIVE, 0.2)),
        success: Rgba::opaque(SUCCESS),
        warning: Rgba::opaque(WARNING),
        on_background: on_bg,
        on_surface: on_surf,
        on_raised,
    }
}

/// Corner-radius/border-width presets in px -- ported from `Units.qml`'s
/// `_cornerRadiusPresets`/`_borderWidthPresets`. Deliberately not scaled by
/// `ui_scale` -- confirmed neither is upstream either.
#[derive(Debug, Clone, Copy)]
pub struct ShapeTokens {
    pub corner_radius_px: f32,
    pub border_width_px: f32,
}

fn corner_radius_px(preset: CornerRadius) -> f32 {
    match preset {
        CornerRadius::Circle => 9999.0,
        CornerRadius::Large => 14.0,
        CornerRadius::Medium => 8.0,
        CornerRadius::Small => 4.0,
        CornerRadius::Disabled => 0.0,
    }
}

fn border_width_px(preset: BorderWidth) -> f32 {
    match preset {
        BorderWidth::Disabled => 0.0,
        BorderWidth::Thin => 0.5,
        BorderWidth::Default => 1.0,
        BorderWidth::Thick => 2.0,
    }
}

/// This library's fixed spacing values (`ui/tokens.slint`'s `spacing-
/// small/medium/large`), scaled by `ui_scale`. Upstream `Units.qml`
/// instead derives spacing from `gridUnit = round(FontMetrics.height *
/// uiScale)` -- there's no Qt-free equivalent of `FontMetrics` available
/// here, so this is a deliberate simplification (a straight multiplier on
/// already-fixed values), not a port of the gridUnit formula itself.
#[derive(Debug, Clone, Copy)]
pub struct SpacingTokens {
    pub small_px: f32,
    pub medium_px: f32,
    pub large_px: f32,
}

const BASE_SPACING_SMALL_PX: f32 = 4.0;
const BASE_SPACING_MEDIUM_PX: f32 = 8.0;
const BASE_SPACING_LARGE_PX: f32 = 16.0;

fn animation_speed_multiplier(preset: AnimationSpeed) -> f32 {
    match preset {
        AnimationSpeed::Slow => 1.75,
        AnimationSpeed::Fast => 0.5,
        AnimationSpeed::Normal => 1.2,
    }
}

fn scaled_duration(base_ms: f32, multiplier: f32, enabled: bool) -> i32 {
    if enabled {
        (base_ms * multiplier).round() as i32
    } else {
        0
    }
}

/// Ported from `Units.qml`'s `veryShortDuration`/`shortDuration`/
/// `longDuration`/`veryLongDuration` -- all zero when `enabled` is false, a
/// `Behavior`/animation bound to any of these then applies its target
/// value immediately instead of animating, no per-call-site branching
/// needed.
#[derive(Debug, Clone, Copy)]
pub struct AnimationTokens {
    pub enabled: bool,
    pub very_short_ms: i32,
    pub short_ms: i32,
    pub long_ms: i32,
    pub very_long_ms: i32,
}

#[derive(Debug, Clone, Copy)]
pub struct ResolvedTheme {
    pub colors: ColorTokens,
    pub shape: ShapeTokens,
    pub spacing: SpacingTokens,
    pub animation: AnimationTokens,
}

/// The least-alpha color that, composited over `ground`, gives `opaque` again
/// (to the nearest 8-bit step). Engine-agnostic: it does not need to know how
/// `opaque` was derived, only the ground it was blended against.
fn translucent_equivalent(opaque: Rgba, ground: RgbColor) -> Rgba {
    let channels = [
        (opaque.r, ground.r),
        (opaque.g, ground.g),
        (opaque.b, ground.b),
    ];
    let needed = |(c, g): (u8, u8)| -> f32 {
        let (c, g) = (c as f32, g as f32);
        if c > g {
            (c - g) / (255.0 - g)
        } else if c < g {
            (g - c) / g
        } else {
            0.0
        }
    };
    let alpha = channels.iter().copied().map(needed).fold(0.0_f32, f32::max);
    let a = (alpha * 255.0).ceil().clamp(0.0, 255.0) as u8;
    if a == 0 {
        return Rgba {
            r: ground.r,
            g: ground.g,
            b: ground.b,
            a: 0,
        };
    }
    let unblend = |(c, g): (u8, u8)| -> u8 {
        let (c, g) = (c as f32, g as f32);
        (g + (c - g) * 255.0 / a as f32).round().clamp(0.0, 255.0) as u8
    };
    Rgba {
        r: unblend(channels[0]),
        g: unblend(channels[1]),
        b: unblend(channels[2]),
        a,
    }
}

/// Every wash (not the text) of `g` as its translucent equivalent over
/// `ground`, the solid color it was blended against.
fn translucent_washes(g: &mut GroundTokens, ground: RgbColor) {
    let t = |c: Rgba| translucent_equivalent(c, ground);
    g.border = t(g.border);
    g.divider = t(g.divider);
    g.hover = t(g.hover);
    g.pressed = t(g.pressed);
    g.selected = t(g.selected);
    g.accent_soft = t(g.accent_soft);
    g.accent_strong = t(g.accent_strong);
    g.border_hover = t(g.border_hover);
    g.destructive_soft = t(g.destructive_soft);
    g.destructive_border = t(g.destructive_border);
    g.success_soft = t(g.success_soft);
    g.success_border = t(g.success_border);
}

impl ColorTokens {
    /// These solid tokens over a system backdrop ([`ThemeSettings::backdrop`]):
    /// the window's ground becomes transparent, the in-window `layer` becomes
    /// the translucent equivalent of `surface` over `background`, and the
    /// washes drawn on the background and surface grounds become their
    /// translucent equivalents over the solid ground they were blended
    /// against -- so they look the same on an opaque `surface` (floating
    /// widgets) and adapt on the translucent `layer`. Text stays opaque: it is
    /// read, not layered, and its contrast was checked against the solid
    /// ground.
    ///
    /// [`resolve`] applies this when [`ThemeSettings::backdrop`] is set. An app
    /// that adjusts the solid tokens itself (its own `background` / `surface` /
    /// ground washes) resolves without the backdrop, makes its adjustments,
    /// and calls this last, so the translucent tokens are derived from the
    /// colors it actually shows.
    pub fn over_backdrop(mut self) -> Self {
        let rgb = |c: Rgba| RgbColor::new(c.r, c.g, c.b);
        let (background, surface) = (rgb(self.background), rgb(self.surface));
        self.window_background = Rgba {
            a: 0,
            ..self.background
        };
        self.layer = translucent_equivalent(self.surface, background);
        translucent_washes(&mut self.on_background, background);
        translucent_washes(&mut self.on_surface, surface);
        self
    }
}

/// Resolves `settings` into concrete token values. Pure arithmetic --
/// cheap enough to call again on every settings change rather than patching
/// individual fields.
pub fn resolve(settings: &ThemeSettings) -> ResolvedTheme {
    let solid = match &settings.engine {
        crate::settings::ThemeEngine::Material(material_settings) => {
            palette::material::resolve_material_colors(material_settings, ground_tokens)
        }
        crate::settings::ThemeEngine::Preset => {
            let accent = settings
                .accent
                .unwrap_or_else(|| palette::default_accent_for(&settings.variant));
            let preset = settings
                .preset_override
                .unwrap_or_else(|| palette::preset_by_id(&settings.variant));
            resolve_colors(preset, accent)
        }
    };
    let colors = if settings.backdrop {
        solid.over_backdrop()
    } else {
        solid
    };

    let multiplier = animation_speed_multiplier(settings.animation_speed);
    let duration = |base_ms: f32| scaled_duration(base_ms, multiplier, settings.animations_enabled);

    ResolvedTheme {
        colors,
        shape: ShapeTokens {
            corner_radius_px: corner_radius_px(settings.corner_radius),
            border_width_px: border_width_px(settings.border_width),
        },
        spacing: SpacingTokens {
            small_px: BASE_SPACING_SMALL_PX * settings.ui_scale,
            medium_px: BASE_SPACING_MEDIUM_PX * settings.ui_scale,
            large_px: BASE_SPACING_LARGE_PX * settings.ui_scale,
        },
        animation: AnimationTokens {
            enabled: settings.animations_enabled,
            very_short_ms: duration(50.0),
            short_ms: duration(150.0),
            long_ms: duration(300.0),
            very_long_ms: duration(500.0),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corner_radius_presets() {
        assert_eq!(corner_radius_px(CornerRadius::Circle), 9999.0);
        assert_eq!(corner_radius_px(CornerRadius::Large), 14.0);
        assert_eq!(corner_radius_px(CornerRadius::Medium), 8.0);
        assert_eq!(corner_radius_px(CornerRadius::Small), 4.0);
        assert_eq!(corner_radius_px(CornerRadius::Disabled), 0.0);
    }

    #[test]
    fn border_width_presets() {
        assert_eq!(border_width_px(BorderWidth::Disabled), 0.0);
        assert_eq!(border_width_px(BorderWidth::Thin), 0.5);
        assert_eq!(border_width_px(BorderWidth::Default), 1.0);
        assert_eq!(border_width_px(BorderWidth::Thick), 2.0);
    }

    #[test]
    fn animations_disabled_zeroes_every_duration() {
        assert_eq!(scaled_duration(50.0, 1.75, false), 0);
        assert_eq!(scaled_duration(500.0, 0.5, false), 0);
    }

    #[test]
    fn animation_speed_scales_base_durations() {
        assert_eq!(
            scaled_duration(50.0, animation_speed_multiplier(AnimationSpeed::Slow), true),
            88
        );
        assert_eq!(
            scaled_duration(
                500.0,
                animation_speed_multiplier(AnimationSpeed::Fast),
                true
            ),
            250
        );
        assert_eq!(
            scaled_duration(
                300.0,
                animation_speed_multiplier(AnimationSpeed::Normal),
                true
            ),
            360
        );
    }

    #[test]
    fn opaque_blend_matches_the_qml_formula() {
        let white = RgbColor::new(255, 255, 255);
        let black = RgbColor::new(0, 0, 0);
        assert_eq!(
            opaque_blend(white, black, 0.5),
            RgbColor::new(128, 128, 128)
        );
    }

    #[test]
    fn ui_scale_scales_spacing_only() {
        let theme = resolve(&ThemeSettings {
            ui_scale: 2.0,
            ..ThemeSettings::default()
        });
        assert_eq!(theme.spacing.small_px, 8.0);
        assert_eq!(theme.spacing.medium_px, 16.0);
        assert_eq!(theme.spacing.large_px, 32.0);
        assert_eq!(
            theme.shape.corner_radius_px, 4.0,
            "shape is unaffected by ui_scale"
        );
    }

    #[test]
    fn default_settings_use_the_dark_variant_with_its_own_accent() {
        let theme = resolve(&ThemeSettings::default());
        let accent = palette::DEFAULT_ACCENT;
        assert_eq!(theme.colors.accent, Rgba::opaque(accent));
        let dark = palette::DARK_PRESET;
        assert_eq!(theme.colors.background, Rgba::opaque(dark.base));
    }

    #[test]
    fn explicit_accent_and_variant_override_the_defaults() {
        let accent = RgbColor::new(0x11, 0x22, 0x33);
        let theme = resolve(&ThemeSettings::preset("catppuccin-mocha", Some(accent)));
        assert_eq!(theme.colors.accent, Rgba::opaque(accent));
        let mocha = palette::preset_by_id("catppuccin-mocha");
        assert_eq!(theme.colors.background, Rgba::opaque(mocha.base));
    }

    #[test]
    fn variant_accent_is_used_when_none_is_given() {
        let theme = resolve(&ThemeSettings::preset("catppuccin-mocha", None));
        assert_eq!(
            theme.colors.accent,
            Rgba::opaque(palette::default_accent_for("catppuccin-mocha"))
        );
    }

    #[test]
    fn material_engine_resolves_all_m3_roles() {
        let c = resolve(&ThemeSettings::default()).colors;
        let hex = |r: Rgba| format!("#{:02x}{:02x}{:02x}", r.r, r.g, r.b);
        println!("primary: {}", hex(c.primary));
        println!("on-primary: {}", hex(c.on_primary));
        println!("primary-container: {}", hex(c.primary_container));
        println!("on-primary-container: {}", hex(c.on_primary_container));
        println!("secondary: {}", hex(c.secondary));
        println!("on-secondary: {}", hex(c.on_secondary));
        println!("secondary-container: {}", hex(c.secondary_container));
        println!("on-secondary-container: {}", hex(c.on_secondary_container));
        println!("tertiary: {}", hex(c.tertiary));
        println!("on-tertiary: {}", hex(c.on_tertiary));
        println!("tertiary-container: {}", hex(c.tertiary_container));
        println!("on-tertiary-container: {}", hex(c.on_tertiary_container));
        println!("error: {}", hex(c.error));
        println!("on-error: {}", hex(c.on_error));
        println!("error-container: {}", hex(c.error_container));
        println!("on-error-container: {}", hex(c.on_error_container));
        println!(
            "surface-container-lowest: {}",
            hex(c.surface_container_lowest)
        );
        println!("surface-container-low: {}", hex(c.surface_container_low));
        println!("surface-container: {}", hex(c.surface_container));
        println!("surface-container-high: {}", hex(c.surface_container_high));
        println!(
            "surface-container-highest: {}",
            hex(c.surface_container_highest)
        );
        println!("outline: {}", hex(c.outline));
        println!("outline-variant: {}", hex(c.outline_variant));

        for variant in [
            crate::palette::material::MaterialVariant::TonalSpot,
            crate::palette::material::MaterialVariant::Vivid,
            crate::palette::material::MaterialVariant::Expressive,
            crate::palette::material::MaterialVariant::FruitSalad,
            crate::palette::material::MaterialVariant::Rainbow,
            crate::palette::material::MaterialVariant::Spritz,
            crate::palette::material::MaterialVariant::Monochrome,
            crate::palette::material::MaterialVariant::Content,
        ] {
            let settings = ThemeSettings::material(crate::palette::material::MaterialSettings {
                seed: RgbColor::new(0x42, 0x85, 0xf4), // Google blue
                variant,
                is_dark: true,
                contrast: 0.0,
                ..Default::default()
            });
            let theme = resolve(&settings);
            assert_eq!(theme.colors.primary.a, 255);
            assert_eq!(theme.colors.on_primary.a, 255);
            assert_eq!(theme.colors.primary_container.a, 255);
            assert_eq!(theme.colors.secondary.a, 255);
            assert_eq!(theme.colors.tertiary.a, 255);
            assert_eq!(theme.colors.surface_container_lowest.a, 255);
            assert_eq!(theme.colors.surface_container_high.a, 255);
            assert_eq!(theme.colors.outline.a, 255);
        }
    }

    #[test]
    fn every_token_is_opaque() {
        for scheme in palette::presets::SCHEMES {
            for v in scheme.variants {
                let c = resolve(&ThemeSettings::preset(v.id, None)).colors;
                for g in [c.on_background, c.on_surface, c.on_raised] {
                    for t in [
                        g.border,
                        g.divider,
                        g.hover,
                        g.pressed,
                        g.selected,
                        g.text_secondary,
                        g.text_disabled,
                        g.accent_soft,
                        g.accent_strong,
                        g.border_hover,
                        g.destructive_soft,
                        g.destructive_border,
                        g.success_soft,
                        g.success_border,
                    ] {
                        assert_eq!(t.a, 255, "{}", v.id);
                    }
                }
            }
        }
    }

    fn backdrop_variants() -> Vec<ThemeSettings> {
        let mut all: Vec<ThemeSettings> = palette::presets::SCHEMES
            .iter()
            .flat_map(|s| s.variants.iter().map(|v| ThemeSettings::preset(v.id, None)))
            .collect();
        for is_dark in [false, true] {
            all.push(ThemeSettings::material(crate::MaterialSettings {
                is_dark,
                ..Default::default()
            }));
        }
        all
    }

    fn over(top: Rgba, ground: Rgba) -> [u8; 3] {
        let a = top.a as f32 / 255.0;
        let mix = |f: u8, b: u8| (f as f32 * a + b as f32 * (1.0 - a)).round() as u8;
        [
            mix(top.r, ground.r),
            mix(top.g, ground.g),
            mix(top.b, ground.b),
        ]
    }

    #[test]
    fn backdrop_washes_blend_back_to_the_solid_tokens_over_their_ground() {
        for solid_settings in backdrop_variants() {
            let solid = resolve(&solid_settings).colors;
            let backdrop = resolve(&ThemeSettings {
                backdrop: true,
                ..solid_settings.clone()
            })
            .colors;
            for (ground, s, b) in [
                (
                    solid.background,
                    solid.on_background,
                    backdrop.on_background,
                ),
                (solid.surface, solid.on_surface, backdrop.on_surface),
            ] {
                assert_washes_blend_back(&solid_settings, ground, s, b);
            }
        }
    }

    fn assert_washes_blend_back(
        solid_settings: &ThemeSettings,
        ground: Rgba,
        s: GroundTokens,
        b: GroundTokens,
    ) {
        {
            for (name, s, b) in [
                ("border", s.border, b.border),
                ("divider", s.divider, b.divider),
                ("hover", s.hover, b.hover),
                ("pressed", s.pressed, b.pressed),
                ("selected", s.selected, b.selected),
                ("accent_soft", s.accent_soft, b.accent_soft),
                ("accent_strong", s.accent_strong, b.accent_strong),
                ("border_hover", s.border_hover, b.border_hover),
                ("destructive_soft", s.destructive_soft, b.destructive_soft),
                (
                    "destructive_border",
                    s.destructive_border,
                    b.destructive_border,
                ),
                ("success_soft", s.success_soft, b.success_soft),
                ("success_border", s.success_border, b.success_border),
            ] {
                let got = over(b, ground);
                for (g, w) in got.into_iter().zip([s.r, s.g, s.b]) {
                    assert!(
                        g.abs_diff(w) <= 1,
                        "{name} in {solid_settings:?}: {b:?} over background = {got:?}, want {s:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn backdrop_only_changes_the_window_ground_and_its_washes() {
        for solid_settings in backdrop_variants() {
            let solid = resolve(&solid_settings).colors;
            let backdrop = resolve(&ThemeSettings {
                backdrop: true,
                ..solid_settings.clone()
            })
            .colors;
            assert_eq!(solid.window_background, solid.background);
            assert_eq!(backdrop.window_background.a, 0);
            assert_eq!(backdrop.background, solid.background);
            assert_eq!(backdrop.background.a, 255);
            assert_eq!(
                backdrop.on_background.text_secondary,
                solid.on_background.text_secondary
            );
            assert_eq!(
                backdrop.on_background.text_disabled,
                solid.on_background.text_disabled
            );
            assert_eq!(backdrop.text_primary, solid.text_primary);
            assert_eq!(
                backdrop.on_surface.text_secondary,
                solid.on_surface.text_secondary
            );
            assert_eq!(
                backdrop.on_surface.text_disabled,
                solid.on_surface.text_disabled
            );
            assert_eq!(backdrop.surface, solid.surface);
            assert_eq!(backdrop.surface_raised, solid.surface_raised);
            assert_eq!(backdrop.on_raised, solid.on_raised);
            assert_eq!(solid.layer, solid.surface);
            let layer = over(backdrop.layer, solid.background);
            for (g, w) in layer
                .into_iter()
                .zip([solid.surface.r, solid.surface.g, solid.surface.b])
            {
                assert!(g.abs_diff(w) <= 1, "layer in {solid_settings:?}");
            }
        }
    }

    #[test]
    fn translucent_equivalent_of_the_ground_itself_is_fully_transparent() {
        let ground = RgbColor::new(10, 20, 30);
        assert_eq!(translucent_equivalent(Rgba::opaque(ground), ground).a, 0);
    }

    #[test]
    fn quiet_text_stays_readable_on_every_ground_of_every_variant() {
        let rgb = |t: Rgba| RgbColor::new(t.r, t.g, t.b);
        for scheme in palette::presets::SCHEMES {
            for v in scheme.variants {
                let c = resolve(&ThemeSettings::preset(v.id, None)).colors;
                for (name, ground, g) in [
                    ("background", c.background, c.on_background),
                    ("surface", c.surface, c.on_surface),
                    ("raised", c.surface_raised, c.on_raised),
                ] {
                    // On the ground itself the floors are absolute; under the
                    // pointer or when selected they are as high as the body
                    // text itself reaches there (the accent wash can leave
                    // even that short of them).
                    for (over, backing, strict) in [
                        ("", rgb(ground), true),
                        (" hovered", rgb(g.hover), false),
                        (" selected", rgb(g.selected), false),
                    ] {
                        let cap = contrast_ratio(rgb(c.text_primary), backing);
                        let floor = |min: f32| if strict { min } else { min.min(cap) - 0.05 };
                        let s = contrast_ratio(rgb(g.text_secondary), backing);
                        let d = contrast_ratio(rgb(g.text_disabled), backing);
                        assert!(
                            s >= floor(TEXT_SECONDARY_MIN_CONTRAST),
                            "{} secondary on{over} {name}: {s}",
                            v.id
                        );
                        assert!(
                            d >= floor(TEXT_DISABLED_MIN_CONTRAST),
                            "{} disabled on{over} {name}: {d}",
                            v.id
                        );
                    }
                }
            }
        }
    }

    /// `ui/tokens.slint`'s literal defaults are the default theme resolved;
    /// this fails (and prints the lines to paste) when they drift apart.
    #[test]
    fn tokens_slint_defaults_match_the_resolved_default_theme() {
        let slint = include_str!("../../origiri/ui/tokens.slint");
        // `name` is a color property, `set.field` a field of a
        // `GroundColors` property (declared one field per line).
        let declared = |path: &str| -> Option<String> {
            let value = |l: &str, prefix: &str, end: char| {
                l.trim()
                    .strip_prefix(prefix)
                    .map(|v| v.trim_end_matches(end).to_string())
            };
            match path.split_once('.') {
                None => {
                    let prefix = format!("in-out property <color> {path}: ");
                    slint.lines().find_map(|l| value(l, &prefix, ';'))
                }
                Some((set, field)) => {
                    let start = format!("in-out property <GroundColors> {set}: {{");
                    let prefix = format!("{field}: ");
                    slint
                        .lines()
                        .skip_while(|l| l.trim() != start)
                        .skip(1)
                        .take_while(|l| l.trim() != "};")
                        .find_map(|l| value(l, &prefix, ','))
                }
            }
        };
        let mut wrong = Vec::new();
        for (path, c) in resolve(&ThemeSettings::default()).colors.slint_properties() {
            let want = format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b);
            if declared(&path).as_deref() != Some(want.as_str()) {
                wrong.push(format!("    {path}: {want}"));
            }
        }
        assert!(
            wrong.is_empty(),
            "tokens.slint is out of date:\n{}",
            wrong.join("\n")
        );
    }

    /// Same check as `tokens_slint_defaults_match_the_resolved_default_theme`,
    /// for `origiri-mobile`'s `ThemeColors` global -- its roles are a named
    /// subset of `ColorTokens`/`GroundTokens` (see
    /// `origiri_mobile::push_mobile_color_tokens!`'s field list, which this
    /// mirrors), not `slint_properties()`'s full desktop vocabulary.
    #[test]
    fn mobile_theme_colors_defaults_match_the_resolved_default_theme() {
        let slint = include_str!("../../origiri-mobile/ui/tokens.slint");
        let declared = |name: &str| -> Option<String> {
            let prefix = format!("in-out property <color> {name}: ");
            slint.lines().find_map(|l| {
                l.trim()
                    .strip_prefix(&prefix)
                    .map(|v| v.trim_end_matches(';').to_string())
            })
        };
        let c = resolve(&ThemeSettings::default()).colors;
        let mapping: [(&str, Rgba); 33] = [
            ("foreground", c.text_primary),
            ("danger", c.destructive),
            ("success", c.success),
            ("warning", c.warning),
            ("separator", c.on_background.divider),
            ("muted", c.on_background.text_secondary),
            ("page-background", c.background),
            ("surface", c.surface),
            ("surface-elevated", c.surface_raised),
            ("card-border", c.on_raised.border),
            ("primary", c.primary),
            ("on-primary", c.on_primary),
            ("primary-container", c.primary_container),
            ("on-primary-container", c.on_primary_container),
            ("secondary", c.secondary),
            ("on-secondary", c.on_secondary),
            ("secondary-container", c.secondary_container),
            ("on-secondary-container", c.on_secondary_container),
            ("tertiary", c.tertiary),
            ("on-tertiary", c.on_tertiary),
            ("tertiary-container", c.tertiary_container),
            ("on-tertiary-container", c.on_tertiary_container),
            ("error", c.error),
            ("on-error", c.on_error),
            ("error-container", c.error_container),
            ("on-error-container", c.on_error_container),
            ("surface-container-lowest", c.surface_container_lowest),
            ("surface-container-low", c.surface_container_low),
            ("surface-container", c.surface_container),
            ("surface-container-high", c.surface_container_high),
            ("surface-container-highest", c.surface_container_highest),
            ("outline", c.outline),
            ("outline-variant", c.outline_variant),
        ];
        let mut wrong = Vec::new();
        for (name, color) in mapping {
            let want = format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b);
            if declared(name).as_deref() != Some(want.as_str()) {
                wrong.push(format!("    in-out property <color> {name}: {want};"));
            }
        }
        assert!(
            wrong.is_empty(),
            "origiri-mobile's ui/tokens.slint ThemeColors is out of date:\n{}",
            wrong.join("\n")
        );
    }
}
