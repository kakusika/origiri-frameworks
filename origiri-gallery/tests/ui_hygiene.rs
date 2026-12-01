//! Headless checks of the gallery app and widget harnesses: rendering,
//! narrow-container overflow, focus behavior, border sharpness. Source-level
//! checks live in `lint.rs`; per-widget geometry (overflow, centering,
//! accessibility, ...) in `hyohon.rs`, over the specimens.

use std::collections::HashSet;
use std::path::PathBuf;

use origiri_gallery::{
    ActionButtonHarness, AppTextFieldHarness, AppWindow, ColorSwatchRowHarness,
    DetailToggleButtonHarness, MenuBarClearanceHarness, SliderFocusHarness, ToggleGroupHarness,
    ToolBarFitHarness, gallery, snapshot,
};
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model, Rgb8Pixel};

#[test]
fn headless_render_and_layout_invariants() {
    let window = snapshot::init_software_platform().expect("init software platform");
    let app = AppWindow::new().expect("create AppWindow");
    let _ctx = gallery::setup_app(&app);
    app.show().expect("show AppWindow");

    let sizes: &[(u32, u32, &str)] = &[
        (1040, 760, "desktop"),
        (640, 760, "narrow"),
    ];

    for &(width, height, label) in sizes {
        for tab in 0..=6 {
            app.set_current_tab(tab);
            let buffer = snapshot::render_settled_frame(&window, width, height);

            assert_eq!(
                buffer.len(),
                (width as usize) * (height as usize),
                "unexpected buffer length on tab {tab} ({label})"
            );

            let mut distinct = HashSet::new();
            for px in &buffer {
                distinct.insert((px.r, px.g, px.b));
                if distinct.len() >= 16 {
                    break;
                }
            }
            assert!(
                distinct.len() >= 8,
                "tab {tab} ({label} {width}x{height}) rendered blank or near-blank ({} distinct colors)",
                distinct.len()
            );

            if tab == 2 {
                let cells = app.get_pane_cells();
                assert!(
                    cells.row_count() > 0,
                    "pane_cells must be populated on PanePage ({label})"
                );
                for (i, cell) in cells.iter().enumerate() {
                    assert!(
                        cell.width > 0.0 && cell.height > 0.0,
                        "pane_cells[{i}] ({label}) has non-positive size: {}x{}",
                        cell.width,
                        cell.height
                    );
                    assert!(
                        cell.x >= 0.0 && cell.y >= 0.0,
                        "pane_cells[{i}] ({label}) has negative origin: ({}, {})",
                        cell.x,
                        cell.y
                    );
                    assert!(
                        cell.x + cell.width <= (width as f32) + 1.0
                            && cell.y + cell.height <= (height as f32) + 1.0,
                        "pane_cells[{i}] ({label}) exceeds viewport {width}x{height}: rect=({}, {}, {}, {})",
                        cell.x,
                        cell.y,
                        cell.width,
                        cell.height
                    );
                }
            }
        }
    }
}

fn check_sentinel_overflow(
    buffer: &[Rgb8Pixel],
    win_w: u32,
    win_h: u32,
    cx: u32,
    cy: u32,
    cw: u32,
    ch: u32,
    label: &str,
) -> Option<String> {
    let sentinel = Rgb8Pixel::new(255, 0, 255);
    let mut overflow_count = 0usize;
    let mut first_overflow = None;

    for y in 0..win_h {
        for x in 0..win_w {
            let inside = x >= cx && x < cx + cw && y >= cy && y < cy + ch;
            if !inside {
                let px = buffer[(y * win_w + x) as usize];
                if px != sentinel {
                    overflow_count += 1;
                    if first_overflow.is_none() {
                        first_overflow = Some((x, y, px));
                    }
                }
            }
        }
    }

    if overflow_count > 0 {
        Some(format!(
            "{label}: {overflow_count} pixels overflowed container ({cx},{cy} {cw}x{ch}); first at {:?}",
            first_overflow
        ))
    } else {
        None
    }
}

#[test]
fn headless_sentinel_overflow_invariants() {
    let window = snapshot::init_software_platform().expect("init software platform");
    let mut failures = Vec::new();

    for &container_w in &[240u32, 480u32] {
        // 1. ToggleGroup (with hover simulation)
        {
            let h = ToggleGroupHarness::new().expect("ToggleGroupHarness");
            h.set_container_width(container_w as f32);
            h.show().expect("show ToggleGroupHarness");
            let win_w = container_w + 64;
            let win_h = 48 + 64;
            window.dispatch_event(WindowEvent::PointerMoved {
                position: LogicalPosition::new(32.0 + 135.0, 32.0 + 16.0),
            });
            let buf = snapshot::render_settled_frame(&window, win_w, win_h);
            if let Some(msg) = check_sentinel_overflow(
                &buf,
                win_w,
                win_h,
                h.get_container_x() as u32,
                h.get_container_y() as u32,
                h.get_container_w() as u32,
                h.get_container_h() as u32,
                &format!("ToggleGroup({container_w}px)"),
            ) {
                failures.push(msg);
            }
        }

        // 2. ColorSwatchRow (15 preset swatches)
        {
            let h = ColorSwatchRowHarness::new().expect("ColorSwatchRowHarness");
            h.set_container_width(container_w as f32);
            h.show().expect("show ColorSwatchRowHarness");
            let win_w = container_w + 64;
            let win_h = 120 + 64;
            let buf = snapshot::render_settled_frame(&window, win_w, win_h);
            if let Some(msg) = check_sentinel_overflow(
                &buf,
                win_w,
                win_h,
                h.get_container_x() as u32,
                h.get_container_y() as u32,
                h.get_container_w() as u32,
                h.get_container_h() as u32,
                &format!("ColorSwatchRow({container_w}px)"),
            ) {
                failures.push(msg);
            }
        }

        // 3. ActionButton with badge
        {
            let h = ActionButtonHarness::new().expect("ActionButtonHarness");
            h.set_container_width(container_w as f32);
            h.set_badge_text("99+".into());
            h.show().expect("show ActionButtonHarness");
            let win_w = container_w + 64;
            let win_h = 64 + 64;
            let buf = snapshot::render_settled_frame(&window, win_w, win_h);
            if let Some(msg) = check_sentinel_overflow(
                &buf,
                win_w,
                win_h,
                h.get_container_x() as u32,
                h.get_container_y() as u32,
                h.get_container_w() as u32,
                h.get_container_h() as u32,
                &format!("ActionButton({container_w}px)"),
            ) {
                failures.push(msg);
            }
        }

        // 4. DetailToggleButton
        {
            let h = DetailToggleButtonHarness::new().expect("DetailToggleButtonHarness");
            h.set_container_width(container_w as f32);
            h.set_checked(true);
            h.show().expect("show DetailToggleButtonHarness");
            let win_w = container_w + 64;
            let win_h = 80 + 64;
            let buf = snapshot::render_settled_frame(&window, win_w, win_h);
            if let Some(msg) = check_sentinel_overflow(
                &buf,
                win_w,
                win_h,
                h.get_container_x() as u32,
                h.get_container_y() as u32,
                h.get_container_w() as u32,
                h.get_container_h() as u32,
                &format!("DetailToggleButton({container_w}px)"),
            ) {
                failures.push(msg);
            }
        }

        // 5. ValueSlider & OptionSlider
        {
            let h = SliderFocusHarness::new().expect("SliderFocusHarness");
            h.set_container_width(container_w as f32);
            h.show().expect("show SliderFocusHarness");
            let win_w = container_w + 64;
            let win_h = 160 + 64;
            let buf = snapshot::render_settled_frame(&window, win_w, win_h);
            if let Some(msg) = check_sentinel_overflow(
                &buf,
                win_w,
                win_h,
                h.get_container_x() as u32,
                h.get_container_y() as u32,
                h.get_container_w() as u32,
                h.get_container_h() as u32,
                &format!("SliderFocusHarness({container_w}px)"),
            ) {
                failures.push(msg);
            }
        }
    }

    assert!(
        failures.is_empty(),
        "Sentinel overflow detected:\n{}",
        failures.join("\n")
    );
}

#[test]
fn headless_overlay_layout_neutrality() {
    let window = snapshot::init_software_platform().expect("init software platform");

    // ActionButton badge must be layout-neutral (identical preferred-width & preferred-height).
    {
        let h = ActionButtonHarness::new().expect("ActionButtonHarness");
        h.show().expect("show ActionButtonHarness");
        let _ = snapshot::render_settled_frame(&window, 240 + 64, 64 + 64);
        let base_pw = h.get_probe_preferred_width();
        let base_ph = h.get_probe_preferred_height();
        let base_w = h.get_probe_width();
        let base_h = h.get_probe_height();

        for badge in ["3", "99+"] {
            h.set_badge_text(badge.into());
            let _ = snapshot::render_settled_frame(&window, 240 + 64, 64 + 64);
            assert_eq!(
                (h.get_probe_preferred_width(), h.get_probe_preferred_height()),
                (base_pw, base_ph),
                "ActionButton preferred size shifted when badge-text={badge:?}"
            );
            assert_eq!(
                (h.get_probe_width(), h.get_probe_height()),
                (base_w, base_h),
                "ActionButton layout size shifted when badge-text={badge:?}"
            );
        }
    }

    // DetailToggleButton checked state must be layout-neutral.
    {
        let h = DetailToggleButtonHarness::new().expect("DetailToggleButtonHarness");
        h.show().expect("show DetailToggleButtonHarness");
        let _ = snapshot::render_settled_frame(&window, 240 + 64, 80 + 64);
        let base_pw = h.get_probe_preferred_width();
        let base_ph = h.get_probe_preferred_height();

        h.set_checked(true);
        let _ = snapshot::render_settled_frame(&window, 240 + 64, 80 + 64);
        assert_eq!(
            (h.get_probe_preferred_width(), h.get_probe_preferred_height()),
            (base_pw, base_ph),
            "DetailToggleButton preferred size shifted when checked=true"
        );
    }
}

fn dispatch_click(window: &slint::platform::software_renderer::MinimalSoftwareWindow, x: f32, y: f32) {
    let pos = LogicalPosition::new(x, y);
    window.dispatch_event(WindowEvent::PointerMoved { position: pos });
    window.dispatch_event(WindowEvent::PointerPressed {
        position: pos,
        button: PointerEventButton::Left,
    });
    window.dispatch_event(WindowEvent::PointerReleased {
        position: pos,
        button: PointerEventButton::Left,
    });
}

#[test]
fn headless_click_away_focus_dismissal() {
    let window = snapshot::init_software_platform().expect("init software platform");
    {
        let h = SliderFocusHarness::new().expect("SliderFocusHarness");
        h.set_container_width(480.0);
        h.show().expect("show SliderFocusHarness");

        let win_w = 480 + 64;
        let win_h = 160 + 64;
        let _ = snapshot::render_settled_frame(&window, win_w, win_h);
        assert!(h.get_bg_has_focus(), "background FocusScope should start focused");
        assert!(!h.get_vs_is_editing(), "ValueSlider should not start editing");

        // Click ValueSlider to enter inline editing / focus.
        let vs_cx = h.get_value_slider_x() + h.get_value_slider_w() / 2.0;
        let vs_cy = h.get_value_slider_y() + h.get_value_slider_h() / 2.0;
        dispatch_click(&window, vs_cx, vs_cy);
        let _ = snapshot::render_settled_frame(&window, win_w, win_h);
        assert!(
            !h.get_bg_has_focus(),
            "clicking ValueSlider should move focus into ValueSlider's TextInput"
        );
        assert!(
            h.get_vs_is_editing(),
            "clicking ValueSlider should enter inline editing mode"
        );

        // Click OptionSlider (another widget) -> ValueSlider must lose focus and exit editing.
        let os_cx = h.get_option_slider_x() + h.get_option_slider_w() / 2.0;
        let os_cy = h.get_option_slider_y() + h.get_option_slider_h() - 12.0;
        dispatch_click(&window, os_cx, os_cy);
        let _ = snapshot::render_settled_frame(&window, win_w, win_h);
        assert!(
            !h.get_vs_is_editing(),
            "clicking OptionSlider should dismiss ValueSlider editing/focus"
        );
        assert!(
            h.get_os_has_focus(),
            "OptionSlider should receive focus when clicked"
        );

        // Re-focus ValueSlider, then click empty background area to dismiss focus.
        dispatch_click(&window, vs_cx, vs_cy);
        let _ = snapshot::render_settled_frame(&window, win_w, win_h);
        assert!(
            h.get_vs_is_editing(),
            "clicking ValueSlider again should re-enter inline editing mode"
        );

        let bg_x = h.get_container_x() + 12.0;
        let bg_y = h.get_container_y() + h.get_container_h() - 12.0;
        dispatch_click(&window, bg_x, bg_y);
        let _ = snapshot::render_settled_frame(&window, win_w, win_h);
        assert!(
            h.get_bg_has_focus(),
            "clicking background should dismiss ValueSlider editing/focus"
        );
        assert!(
            !h.get_vs_is_editing(),
            "ValueSlider should exit editing after clicking background"
        );
    }

    // Verify AppWindow's root-level click-away focus dismissal.
    {
        let app = AppWindow::new().expect("create AppWindow");
        let _ctx = gallery::setup_app(&app);
        app.show().expect("show AppWindow");
        let _ = snapshot::render_settled_frame(&window, 1040, 760);
        assert!(
            app.get_bg_has_focus(),
            "AppWindow root FocusScope should start focused"
        );

        // Tab moves focus into a child focusable control.
        window.dispatch_event(WindowEvent::KeyPressed {
            text: slint::platform::Key::Tab.into(),
        });
        window.dispatch_event(WindowEvent::KeyReleased {
            text: slint::platform::Key::Tab.into(),
        });
        let _ = snapshot::render_settled_frame(&window, 1040, 760);
        assert!(
            !app.get_bg_has_focus(),
            "Tab should move focus away from AppWindow root FocusScope"
        );

        // Clicking empty space in AppWindow header/background restores root focus.
        dispatch_click(&window, 240.0, 24.0);
        let _ = snapshot::render_settled_frame(&window, 1040, 760);
        assert!(
            app.get_bg_has_focus(),
            "clicking empty space in AppWindow should dismiss child focus back to root"
        );
    }
}

#[test]
fn headless_border_sharpness_at_scale_1() {
    let window = snapshot::init_software_platform().expect("init software platform");
    window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: 1.0 });

    let assert_sharp_top_border = |buffer: &[Rgb8Pixel],
                                   win_w: u32,
                                   sample_x: u32,
                                   top_y: u32,
                                   label: &str| {
        let outer = buffer[((top_y - 1) * win_w + sample_x) as usize];
        let border = buffer[(top_y * win_w + sample_x) as usize];
        let inner = buffer[((top_y + 3) * win_w + sample_x) as usize];

        assert_ne!(border, outer, "{label}: expected visible border at y={top_y}");
        for dy in 0..=2u32 {
            let px = buffer[((top_y + dy) * win_w + sample_x) as usize];
            assert!(
                px == border || px == inner,
                "{label}: subpixel-blended intermediate color {:?} at y={} (outer={:?}, border={:?}, inner={:?})",
                px,
                top_y + dy,
                outer,
                border,
                inner
            );
        }
    };

    // AppTextField: unfocused (1px) and focused (currently 1.5px -> subpixel blend!)
    {
        let h = AppTextFieldHarness::new().expect("AppTextFieldHarness");
        h.show().expect("show AppTextFieldHarness");
        let win_w = 240 + 64;
        let win_h = 64 + 64;
        let buf = snapshot::render_settled_frame(&window, win_w, win_h);
        let sample_x = (h.get_field_x() + h.get_field_w() / 2.0) as u32;
        let top_y = h.get_field_y() as u32;
        assert_sharp_top_border(&buf, win_w, sample_x, top_y, "AppTextField(unfocused)");

        // Click to focus AppTextField.
        dispatch_click(
            &window,
            h.get_field_x() + h.get_field_w() / 2.0,
            h.get_field_y() + h.get_field_h() / 2.0,
        );
        let buf_focused = snapshot::render_settled_frame(&window, win_w, win_h);
        assert!(h.get_field_has_focus(), "AppTextField should be focused");
        assert_sharp_top_border(&buf_focused, win_w, sample_x, top_y, "AppTextField(focused)");
    }

    // DetailToggleButton: unchecked and checked
    {
        let h = DetailToggleButtonHarness::new().expect("DetailToggleButtonHarness");
        h.show().expect("show DetailToggleButtonHarness");
        let win_w = 240 + 64;
        let win_h = 80 + 64;
        let buf = snapshot::render_settled_frame(&window, win_w, win_h);
        let sample_x = (h.get_btn_x() + h.get_btn_w() / 2.0) as u32;
        let top_y = h.get_btn_y() as u32;
        assert_sharp_top_border(&buf, win_w, sample_x, top_y, "DetailToggleButton(unchecked)");

        h.set_checked(true);
        let buf_checked = snapshot::render_settled_frame(&window, win_w, win_h);
        assert_sharp_top_border(&buf_checked, win_w, sample_x, top_y, "DetailToggleButton(checked)");
    }
}

#[test]
fn golden_snapshots_match() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let golden_dir = manifest_dir.join("tests/snapshots");
    let update = std::env::var("ORIGIRI_UPDATE_SNAPSHOTS").as_deref() == Ok("1");
    snapshot::verify_snapshots(&golden_dir, update)
        .expect("golden snapshots must match rendered frames");
}

#[test]
fn headless_toolbar_horizontal_fit() {
    let window = snapshot::init_software_platform().expect("init software platform");
    let h = ToolBarFitHarness::new().expect("ToolBarFitHarness");
    h.show().expect("show ToolBarFitHarness");

    for width in [640u32, 820, 1040] {
        h.set_container_width(width as f32);
        let win_w = width + 64;
        let win_h = 40 + 64;
        let buf = snapshot::render_settled_frame(&window, win_w, win_h);

        if let Some(msg) = check_sentinel_overflow(
            &buf,
            win_w,
            win_h,
            h.get_container_x() as u32,
            h.get_container_y() as u32,
            h.get_container_w() as u32,
            h.get_container_h() as u32,
            &format!("ToolBarFit({width}px)"),
        ) {
            panic!("{msg}");
        }

        let right_bound = h.get_tb_x() + h.get_tb_w() - h.get_tb_padding_right();
        let items = [
            ("btn1", h.get_btn1_x(), h.get_btn1_w()),
            ("sep", h.get_sep_x(), h.get_sep_w()),
            ("btn2", h.get_btn2_x(), h.get_btn2_w()),
            ("btn3", h.get_btn3_x(), h.get_btn3_w()),
            ("btn4", h.get_btn4_x(), h.get_btn4_w()),
            ("label", h.get_label_x(), h.get_label_w()),
        ];
        for (name, ix, iw) in items {
            assert!(
                ix + iw <= right_bound + 0.5,
                "ToolBarFit({width}px) child `{name}` overflows right bound: {} + {} = {} > {}",
                ix,
                iw,
                ix + iw,
                right_bound
            );
        }
    }
}

#[test]
fn headless_menu_bar_bottom_clearance() {
    let window = snapshot::init_software_platform().expect("init software platform");
    let h = MenuBarClearanceHarness::new().expect("MenuBarClearanceHarness");
    h.show().expect("show MenuBarClearanceHarness");
    let _ = snapshot::render_settled_frame(&window, 640 + 64, 260 + 64);

    // 1. HeaderMenuBar + ToolBar vertical clearance (>= 4px)
    let hmb_bottom = h.get_hmb_y() + h.get_hmb_h();
    let tb_top = h.get_tb_y();
    let header_clearance = tb_top - hmb_bottom;
    assert!(
        header_clearance >= 4.0,
        "HeaderMenuBar -> ToolBar vertical clearance must be >= 4px, got {header_clearance:.1}px"
    );

    // 2. PaneHost-style MenuBar (ファイル / 追加 / 表示) -> active underline clearance (>= 4px)
    let mb_bottom = h.get_pane_mb_y() + h.get_pane_mb_h();
    let underline_top = h.get_pane_underline_y();
    let pane_clearance = underline_top - mb_bottom;
    assert!(
        pane_clearance >= 4.0,
        "PaneHost MenuBar -> active underline clearance must be >= 4px, got {pane_clearance:.1}px"
    );
}
