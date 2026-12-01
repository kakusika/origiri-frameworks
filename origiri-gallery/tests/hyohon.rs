//! Specimen suite: every observation over every origiri specimen under every
//! theme x scale factor, plus edge-case args and interaction probes
//! (hover, pressed, focus). Specimens live in
//! `crates/origiri/specimens/`; every component `widgets.slint` exports
//! must appear in one (coverage).
//!
//! - `HYOHON_UPDATE=1` rewrites the per-frame goldens in `tests/specimens/`.
//! - `HYOHON_UPDATE_BASELINE=1` accepts the current findings into
//!   `tests/hyohon.baseline`.
//!
//! Runs as its own test binary: hyohon installs its own headless platform.

use std::path::PathBuf;

use origiri_gallery::theme;
use origiri_hyohon::{
    Condition, EdgeCases, Hyohon, Interaction, Matrix, Scale, Stage, Value, observe,
};
use origiri_theme::ThemeSettings;
use slint::Brush;

mod compiled {
    pub mod action_button {
        include!(concat!(env!("OUT_DIR"), "/specimen_action_button.rs"));
    }
    pub mod toggle_group {
        include!(concat!(env!("OUT_DIR"), "/specimen_toggle_group.rs"));
    }
    pub mod app_text_field {
        include!(concat!(env!("OUT_DIR"), "/specimen_app_text_field.rs"));
    }
}

/// An origiri theme variant, pushed onto the specimen's exported `Tokens`.
struct OrigiriTheme {
    variant: &'static str,
}

impl OrigiriTheme {
    fn light_and_dark() -> [OrigiriTheme; 2] {
        [
            OrigiriTheme { variant: "dark" },
            OrigiriTheme { variant: "light" },
        ]
    }
}

impl Condition for OrigiriTheme {
    fn label(&self) -> String {
        self.variant.to_string()
    }

    fn prepare(&self, stage: &mut Stage) -> Result<(), String> {
        let settings = ThemeSettings {
            variant: self.variant.to_string(),
            ..ThemeSettings::default()
        };
        let resolved = origiri_theme::resolve(&settings);
        for (name, rgba) in origiri::color_tokens_by_name!(resolved.colors) {
            stage.set_global(
                "Tokens",
                &name,
                Value::Brush(Brush::SolidColor(theme::color(rgba))),
            )?;
        }
        for (name, value) in theme::scalar_tokens(&resolved) {
            stage.set_global("Tokens", name, Value::Number(f64::from(value)))?;
        }
        Ok(())
    }
}

/// Drag-only affordances: the keyboard reaches their function another way
/// (window and pane commands, list keys), so they need no role or focus.
const POINTER_ONLY: &[&str] = &[
    // Window edge / corner resize handles.
    "ResizeEdges",
    // Drag-to-move title bar of a floating window.
    "FloatingWindow::header-touch",
    // Drag-select rectangle over a content area.
    "RubberBandArea",
    // Splitter / column-resize grips.
    "PaneHost::grip",
    // Clicking a pane header activates the pane; the keyboard activates
    // panes from the pane list.
    "PaneHost::header-click",
    "TableView::grip",
    // Slint's own std-widgets ScrollBar (the list scrolls with keys).
    "ScrollBar",
];

/// Parts that must sit vertically centered in their container (and clear
/// of its border, where an inset is given), in every frame.
fn centering() -> observe::Centered {
    observe::Centered::default()
        // Bars: mixed-height controls share one centre line.
        .within(
            "Bar",
            ["HamburgerButton", "DragHandle", "IconStack", "Text"],
        )
        .within_inset(
            "ToolBar",
            1.0,
            ["ActionButton", "ToolBarSeparator::line", "Text"],
        )
        .within(
            "FloatingWindow::header",
            [
                "FloatingWindow::min-btn",
                "FloatingWindow::max-btn",
                "FloatingWindow::close-btn",
            ],
        )
        .within("InlineIconButton", ["InlineIconButton::glyph"])
        // Banners stay centered when the message wraps (long-text edge case).
        .within("IoErrorBanner", ["IoErrorBanner::label"])
        .within_inset(
            "IoErrorBanner",
            1.0,
            ["IoErrorBanner::badge", "IoErrorBanner::close-btn"],
        )
        .within("IoErrorBanner::badge", ["IoErrorBanner::badge-text"])
        .within("ToastNotification::banner", ["ToastNotification::label"])
        .within_inset(
            "ToastNotification::banner",
            1.0,
            ["ToastNotification::close-btn"],
        )
        .within(
            "NumberInput::step-down-rect",
            ["NumberInput::step-down-text"],
        )
        .within("NumberInput::step-up-rect", ["NumberInput::step-up-text"])
        .within_inset(
            "NumberInput",
            1.0,
            ["NumberInput::step-down-text", "NumberInput::step-up-text"],
        )
        .within("CheckBox", ["CheckBox::box"])
        .within("RadioButton", ["RadioButton::circle"])
        .within_inset("Chip::frame", 1.0, ["Chip::label"])
        .within("SearchField", ["SearchField::input"])
        .within_inset("SearchField", 1.0, ["SearchField::search-icon"])
        .within("DetailToggleButton", ["DetailToggleButton::text-col"])
        .within_inset(
            "DetailToggleButton",
            2.0,
            ["DetailToggleButton::check-circle"],
        )
}

#[test]
fn specimens() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let library_paths = origiri_build::library_paths();
    let widgets = origiri_hyohon_lint::exported_components(
        &workspace_root.join("crates/origiri/ui/widgets.slint"),
        &library_paths,
    )
    .expect("widgets.slint exports");

    Hyohon::new(workspace_root)
        .library_paths(library_paths)
        .specimens("crates/origiri/specimens")
        .conditions(
            Matrix::new()
                .axis(OrigiriTheme::light_and_dark())
                .axis(Scale::of([1.0, 1.25, 1.5, 2.0])),
        )
        .edge_cases(EdgeCases::default())
        .probes(Interaction::all())
        .observe_all(observe::standard_with(
            observe::Accessibility::default().pointer_only(POINTER_ONLY),
        ))
        .observe(centering())
        .observe(observe::Coverage::new(widgets))
        .golden(
            "origiri-gallery/tests/specimens",
            env!("CARGO_TARGET_TMPDIR"),
        )
        .baseline("origiri-gallery/tests/hyohon.baseline")
        .parity(
            "ActionButtonSpecimen",
            compiled::action_button::ActionButtonSpecimen::new,
        )
        .parity(
            "ToggleGroupSpecimen",
            compiled::toggle_group::ToggleGroupSpecimen::new,
        )
        .parity(
            "AppTextFieldSpecimen",
            compiled::app_text_field::AppTextFieldSpecimen::new,
        )
        .run()
        .assert_clean();
}
