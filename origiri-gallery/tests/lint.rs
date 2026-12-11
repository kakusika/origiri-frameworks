//! Source-level checks over every `.slint` file of the gallery and the
//! origiri widget library (`origiri-hyohon-lint`). Suppress a finding with
//! `// lint-allow: <reason>` on its line.

use std::path::PathBuf;

use origiri_hyohon_lint::{Lint, rules};

/// Glyphs that stand in for UI controls; use an `Icon` instead.
const UI_CONTROL_GLYPHS: [char; 13] = [
    '×', '✕', '✖', '‹', '›', '▾', '▸', '▼', '▲', '—', '□', '▢', '❐',
];

#[test]
fn slint_sources() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    Lint::new(workspace_root)
        .sources([
            "origiri-gallery/ui",
            "crates/origiri/ui",
            "views/keyboard/ui",
        ])
        .rule(
            rules::LengthLiterals::new(
                "spacing-tokens",
                [
                    "padding",
                    "padding-left",
                    "padding-right",
                    "padding-top",
                    "padding-bottom",
                    "spacing",
                ],
            )
            .hint("use `Tokens.spacing-*`"),
        )
        .rule(
            rules::LengthLiterals::new("border-width-tokens", ["border-width"])
                .hint("use `Tokens.border-width*` or `0px`")
                .declarations(false),
        )
        .rule(rules::FractionalPx)
        .rule(rules::RoundedCentering)
        .rule(rules::ParentSizeInPaddedLayout)
        .rule(
            rules::HorizontalLayoutCentering::default().fixed_widgets_in(
                ["BarStart", "BarCenter", "BarEnd", "ToolBar"],
                ["ActionButton"],
            ),
        )
        .rule(rules::ClippedTextElides)
        .rule(rules::CenteredTextHeight)
        .rule(rules::ForbiddenGlyphs::new(UI_CONTROL_GLYPHS))
        // origiri's layers, lowest first (see ui/widgets.slint).
        .rule(
            rules::LayerImports::new(
                "@origiri",
                "crates/origiri/ui",
                ["tokens.slint", "impl", "ground", "behavior", "widgets"],
            )
            .entries(["widgets.slint"]),
        )
        .rule(
            rules::ForbiddenProperties::new(
                "ground-colors",
                "Tokens",
                ["on-background", "on-surface", "on-raised"],
            )
            .hint("read a ground's colors through `Tokens.on(ground)`"),
        )
        .run()
        .assert_clean();
}

/// The same checks over origiri-mobile's widget library, with its own
/// tokens (`Metrics`; it has no border-width token).
#[test]
fn mobile_slint_sources() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    Lint::new(workspace_root)
        .sources(["crates/origiri-mobile/ui"])
        .rule(
            rules::LengthLiterals::new(
                "spacing-tokens",
                [
                    "padding",
                    "padding-left",
                    "padding-right",
                    "padding-top",
                    "padding-bottom",
                    "spacing",
                ],
            )
            .hint("use `Metrics.spacing-*`"),
        )
        .rule(rules::FractionalPx)
        .rule(rules::RoundedCentering)
        .rule(rules::ParentSizeInPaddedLayout)
        .rule(rules::HorizontalLayoutCentering::default())
        .rule(rules::ClippedTextElides)
        .rule(rules::CenteredTextHeight)
        .rule(rules::ForbiddenGlyphs::new(UI_CONTROL_GLYPHS))
        .run()
        .assert_clean();
}
