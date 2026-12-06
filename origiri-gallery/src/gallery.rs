use std::cell::RefCell;
use std::rc::Rc;

use origiri_panes::edit::DividerDragBaseline;
use origiri_panes::layout::{CellKind, LayoutMetrics, PaneRect, Rect, layout_tree};
use origiri_panes::outline::{OutlineKind, OutlineRow, outline};
use origiri_panes::pane_tree::{GroupChild, PaneNode, PaneTree, SplitChild};
use origiri_theme::palette::RgbColor;
use origiri_theme::{AnimationSpeed, BorderWidth, CornerRadius, ThemeSettings};
use serde_json::json;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::{
    AppWindow, EditableListEntry, KeyboardKey, PaneCell, PaneOutlineRow, theme, viewport_demo,
};

/// Holds long-lived resources (such as repeating timers) required by the
/// wired `AppWindow` callbacks. Keep this alive for the lifetime of the window.
pub struct GalleryContext {
    _redraw_timer: slint::Timer,
}

/// Wires all themes, models, and callbacks on `app` for both interactive and
/// offscreen snapshot modes.
pub fn setup_app(app: &AppWindow) -> GalleryContext {
    theme::apply_default(app);
    setup_pane_tree(app);
    setup_editable_list(app);
    let redraw_timer = setup_viewport_demo(app);
    setup_settings(app);
    setup_keyboard(app);

    GalleryContext {
        _redraw_timer: redraw_timer,
    }
}

fn resolve_variant(scheme: &str, is_dark: bool) -> &'static str {
    match scheme {
        "fluent" => {
            if is_dark {
                "fluent-dark"
            } else {
                "fluent-light"
            }
        }
        "blender" => {
            if is_dark {
                "blender-dark"
            } else {
                "blender-light"
            }
        }
        "tokyonight" => {
            if is_dark {
                "tokyonight-night"
            } else {
                "tokyonight-day"
            }
        }
        "catppuccin" => {
            if is_dark {
                "catppuccin-mocha"
            } else {
                "catppuccin-latte"
            }
        }
        "flexoki" => {
            if is_dark {
                "flexoki-dark"
            } else {
                "flexoki-light"
            }
        }
        _ => {
            if is_dark {
                "dark"
            } else {
                "light"
            }
        }
    }
}

fn create_demo_tree() -> PaneNode {
    PaneNode::Split {
        id: Some(0),
        orientation: "horizontal".into(),
        children: vec![
            SplitChild {
                size: 0.25,
                node: PaneNode::Drawer {
                    id: 1,
                    current_index: 0,
                    expanded: true,
                    children: vec![GroupChild {
                        node: PaneNode::Pane {
                            id: 2,
                            title: "Explorer".into(),
                            view_type: "notes".into(),
                            props: json!({}),
                        },
                    }],
                },
            },
            SplitChild {
                size: 0.45,
                node: PaneNode::Tabs {
                    id: 3,
                    current_index: 0,
                    children: vec![
                        GroupChild {
                            node: PaneNode::Pane {
                                id: 4,
                                title: "Kanban Board".into(),
                                view_type: "board".into(),
                                props: json!({}),
                            },
                        },
                        GroupChild {
                            node: PaneNode::Pane {
                                id: 5,
                                title: "Schedule".into(),
                                view_type: "calendar".into(),
                                props: json!({}),
                            },
                        },
                    ],
                },
            },
            SplitChild {
                size: 0.30,
                node: PaneNode::Pane {
                    id: 6,
                    title: "Notes".into(),
                    view_type: "notes".into(),
                    props: json!({}),
                },
            },
        ],
    }
}

fn kind_str(kind: CellKind) -> &'static str {
    match kind {
        CellKind::Content => "content",
        CellKind::TabLabel => "tab-label",
        CellKind::TabAdd => "tab-add",
        CellKind::DrawerRail => "drawer-rail",
        CellKind::Divider => "divider",
        CellKind::GroupFrame => "group-frame",
        CellKind::Leaf => "leaf",
        CellKind::Header => "header",
    }
}

fn to_cell(r: &PaneRect) -> PaneCell {
    PaneCell {
        x: r.rect.x,
        y: r.rect.y,
        width: r.rect.w,
        height: r.rect.h,
        z: r.z,
        kind: SharedString::from(kind_str(r.kind)),
        id: r.id,
        child_id: r.child_id,
        index: r.index,
        extra: r.extra,
        view_type: SharedString::from(r.view_type.as_str()),
        title: SharedString::from(r.title.as_str()),
        active: r.active,
        menus: slint::ModelRc::default(),
    }
}

fn to_outline_row(r: &OutlineRow) -> PaneOutlineRow {
    PaneOutlineRow {
        depth: r.depth as i32,
        kind: SharedString::from(match r.kind {
            OutlineKind::Pane => "pane",
            OutlineKind::Tabs => "tabs",
            OutlineKind::Drawer => "drawer",
            OutlineKind::Split => "split",
        }),
        node_id: r.node_id.unwrap_or(-1),
        leaf_id: r.enclosing_leaf_id.unwrap_or(-1),
        title: SharedString::from(r.title.as_str()),
        view_type: SharedString::from(r.view_type.as_str()),
        child_count: r.child_count as i32,
        horizontal: r.horizontal,
        expanded: r.expanded,
        is_current_tab: r.is_current_tab,
        // The gallery keeps no active-leaf state of its own.
        active: false,
    }
}

struct AppState {
    tree: PaneTree,
    viewport: Rect,
    metrics: LayoutMetrics,
    maximized_leaf_id: Option<i32>,
    cells_model: Rc<VecModel<PaneCell>>,
    divider_drag: Option<DividerDragBaseline>,
}

fn relayout(state: &Rc<RefCell<AppState>>, app: &AppWindow) {
    let st = state.borrow();
    let rects = match &st.tree.root {
        Some(root) => layout_tree(root, st.viewport, &st.metrics, None, st.maximized_leaf_id),
        None => Vec::new(),
    };
    let cells: Vec<PaneCell> = rects.iter().map(to_cell).collect();
    let model = st.cells_model.clone();
    app.set_maximized_leaf_id(st.maximized_leaf_id.unwrap_or(-1));
    let outline_rows: Vec<PaneOutlineRow> = outline(st.tree.root.as_ref())
        .iter()
        .map(to_outline_row)
        .collect();
    drop(st);
    app.set_pane_outline(ModelRc::from(Rc::new(VecModel::from(outline_rows))));

    let new_len = cells.len();
    for (i, cell) in cells.into_iter().enumerate() {
        if i < model.row_count() {
            model.set_row_data(i, cell);
        } else {
            model.push(cell);
        }
    }
    while model.row_count() > new_len {
        model.remove(model.row_count() - 1);
    }
}

fn setup_pane_tree(app: &AppWindow) {
    let cells_model = Rc::new(VecModel::default());
    let state = Rc::new(RefCell::new(AppState {
        tree: PaneTree::new(Some(create_demo_tree())),
        viewport: Rect::new(0.0, 0.0, 1040.0, 660.0),
        metrics: LayoutMetrics::default(),
        maximized_leaf_id: None,
        cells_model: cells_model.clone(),
        divider_drag: None,
    }));

    app.set_pane_cells(ModelRc::from(cells_model));

    // Initial layout
    relayout(&state, app);

    // Relayout on size change
    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_relayout(move |w, h| {
            if let Some(app) = app_weak.upgrade() {
                {
                    let mut st = state.borrow_mut();
                    st.viewport = Rect::new(0.0, 0.0, w, h);
                }
                relayout(&state, &app);
            }
        });
    }

    // Tab selection
    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_select_tab(move |group_id, index| {
            if let Some(app) = app_weak.upgrade() {
                {
                    let mut st = state.borrow_mut();
                    if let Some(root) = st.tree.root.as_mut() {
                        if let Some(PaneNode::Tabs { current_index, .. }) =
                            root.find_node_mut(group_id)
                        {
                            *current_index = index as usize;
                        }
                    }
                }
                app.set_pane_status(
                    format!("Switched to tab index {} in group {}", index, group_id).into(),
                );
                relayout(&state, &app);
            }
        });
    }

    // Toggle drawer
    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_toggle_drawer(move |drawer_id| {
            if let Some(app) = app_weak.upgrade() {
                {
                    state.borrow_mut().tree.toggle_drawer_expanded(drawer_id);
                }
                app.set_pane_status(format!("Toggled drawer {}", drawer_id).into());
                relayout(&state, &app);
            }
        });
    }

    // Structure viewer actions, applied with origiri-panes' own tree edits.
    // "activate" only reports: the gallery keeps no active-leaf state.
    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_manager_action(move |node_id, leaf_id, name| {
            if let Some(app) = app_weak.upgrade() {
                {
                    let mut st = state.borrow_mut();
                    let tree = &mut st.tree;
                    match name.as_str() {
                        "toggle-expanded" => {
                            tree.toggle_drawer_expanded(node_id);
                        }
                        "convert-to-drawer" | "convert-to-tabs" => {
                            tree.convert_group(node_id);
                        }
                        "close-all-tabs" => {
                            tree.close_all_tabs(node_id);
                        }
                        "close-group" => {
                            tree.close_group(node_id);
                        }
                        "close" => {
                            // A pane inside a group closes as a tab; a
                            // standalone pane is its own leaf.
                            if leaf_id == node_id {
                                tree.remove_standalone(node_id);
                            } else {
                                tree.close_tab(leaf_id, node_id);
                            }
                        }
                        _ => {}
                    }
                    tree.prune_empty_groups(&[]);
                }
                app.set_pane_status(
                    format!("Manager: {} (node {}, leaf {})", name, node_id, leaf_id).into(),
                );
                relayout(&state, &app);
            }
        });
    }

    // Resize divider start
    {
        let state = state.clone();
        app.on_resize_divider_start(move |split_id, index| {
            let mut st = state.borrow_mut();
            st.divider_drag = st.tree.divider_baseline(split_id, index as usize);
        });
    }

    // Resize divider moving
    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_resize_divider(move |split_id, _index, pair_px, total_delta_px| {
            if let Some(app) = app_weak.upgrade() {
                let mut st = state.borrow_mut();
                let baseline = st.divider_drag.filter(|b| b.split_id == split_id);
                if let Some(baseline) = baseline {
                    st.tree.resize_pair(baseline, pair_px, total_delta_px);
                }
                drop(st);
                relayout(&state, &app);
            }
        });
    }

    // Resize divider end
    {
        let state = state.clone();
        app.on_resize_divider_end(move || {
            let mut st = state.borrow_mut();
            st.divider_drag = None;
        });
    }

    // Toggle maximize
    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_toggle_maximize(move |leaf_id| {
            if let Some(app) = app_weak.upgrade() {
                {
                    let mut st = state.borrow_mut();
                    st.maximized_leaf_id = if st.maximized_leaf_id == Some(leaf_id) {
                        None
                    } else {
                        Some(leaf_id)
                    };
                }
                relayout(&state, &app);
            }
        });
    }
}

fn setup_editable_list(app: &AppWindow) {
    let list_model = Rc::new(VecModel::from(vec![
        EditableListEntry {
            label: "Layer 1 (Background)".into(),
        },
        EditableListEntry {
            label: "Layer 2 (Main Art)".into(),
        },
        EditableListEntry {
            label: "Layer 3 (Overlay)".into(),
        },
    ]));
    app.set_editable_items(ModelRc::from(list_model.clone()));

    {
        let list_model = list_model.clone();
        app.on_list_add_requested(move || {
            let next_num = list_model.row_count() + 1;
            list_model.push(EditableListEntry {
                label: format!("Layer {} (New)", next_num).into(),
            });
        });
    }

    {
        let list_model = list_model.clone();
        app.on_list_remove_requested(move |index| {
            let idx = index as usize;
            if idx < list_model.row_count() {
                list_model.remove(idx);
            }
        });
    }

    {
        let list_model = list_model.clone();
        app.on_list_move_up_requested(move |index| {
            let idx = index as usize;
            if idx > 0 && idx < list_model.row_count() {
                let a = list_model.row_data(idx).unwrap();
                let b = list_model.row_data(idx - 1).unwrap();
                list_model.set_row_data(idx - 1, a);
                list_model.set_row_data(idx, b);
            }
        });
    }

    {
        let list_model = list_model.clone();
        app.on_list_move_down_requested(move |index| {
            let idx = index as usize;
            if idx + 1 < list_model.row_count() {
                let a = list_model.row_data(idx).unwrap();
                let b = list_model.row_data(idx + 1).unwrap();
                list_model.set_row_data(idx + 1, a);
                list_model.set_row_data(idx, b);
            }
        });
    }
}

fn setup_viewport_demo(app: &AppWindow) -> slint::Timer {
    let viewport_demo = Rc::new(RefCell::new(viewport_demo::ViewportDemo::new()));

    {
        let viewport_demo = viewport_demo.clone();
        app.on_viewport_resized(move |w, h| {
            viewport_demo
                .borrow_mut()
                .resize(w.max(1.0) as u32, h.max(1.0) as u32);
        });
    }

    {
        let viewport_demo = viewport_demo.clone();
        let app_weak = app.as_weak();
        app.on_viewport_toggle_pause(move || {
            let paused = viewport_demo.borrow_mut().toggle_pause();
            if let Some(app) = app_weak.upgrade() {
                app.set_viewport_paused(paused);
            }
        });
    }

    {
        let viewport_demo = viewport_demo.clone();
        app.on_viewport_speed_changed(move |speed| {
            viewport_demo.borrow_mut().set_speed(speed);
        });
    }

    {
        let viewport_demo = viewport_demo.clone();
        let app_weak = app.as_weak();
        let _ = app.window().set_rendering_notifier(move |state, api| {
            let slint::GraphicsAPI::WGPU30 { device, queue, .. } = api else {
                return;
            };
            let Some(app) = app_weak.upgrade() else {
                return;
            };

            if matches!(state, slint::RenderingState::BeforeRendering) {
                if let Some((img, w, h, fps_opt)) = viewport_demo.borrow_mut().render(device, queue)
                {
                    app.set_viewport_image(img);
                    app.set_viewport_width(w as i32);
                    app.set_viewport_height(h as i32);
                    if let Some(fps) = fps_opt {
                        app.set_viewport_fps(fps);
                    }
                }
            }
        });
    }

    // Continuous redraw timer for viewport animation
    let redraw_timer = slint::Timer::default();
    {
        let app_weak = app.as_weak();
        redraw_timer.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(16),
            move || {
                if let Some(app) = app_weak.upgrade() {
                    if app.get_current_tab() == 4 && !app.get_viewport_paused() {
                        app.window().request_redraw();
                    }
                }
            },
        );
    }

    redraw_timer
}

fn setup_settings(app: &AppWindow) {
    let theme_settings = Rc::new(RefCell::new(ThemeSettings::default()));
    let current_scheme = Rc::new(RefCell::new("origiri".to_string()));
    let current_is_dark = Rc::new(RefCell::new(true));

    app.set_settings_system_scheme_available(origiri_theme::os::detect().full_palette.is_some());

    let apply_theme_fn = {
        let theme_settings = theme_settings.clone();
        let app_weak = app.as_weak();
        Rc::new(move || {
            if let Some(app) = app_weak.upgrade() {
                let st = theme_settings.borrow();
                theme::apply_settings(&app, &st);
            }
        })
    };

    {
        let current_scheme = current_scheme.clone();
        let current_is_dark = current_is_dark.clone();
        let theme_settings = theme_settings.clone();
        let apply_fn = apply_theme_fn.clone();
        let app_weak = app.as_weak();
        app.on_set_scheme(move |scheme| {
            *current_scheme.borrow_mut() = scheme.to_string();
            let (os_accent, os_full_palette) = if scheme == "system" {
                let os_theme = origiri_theme::os::detect();
                let is_dark = os_theme.color_scheme == origiri_theme::os::ColorScheme::Dark;
                *current_is_dark.borrow_mut() = is_dark;
                (os_theme.accent, os_theme.full_palette)
            } else {
                (None, None)
            };
            let var = resolve_variant(&scheme, *current_is_dark.borrow());
            let mut st = theme_settings.borrow_mut();
            st.variant = var.to_string();
            st.preset_override = os_full_palette;
            if let Some(accent) = os_accent {
                st.accent = Some(accent);
            }
            drop(st);
            if let Some(app) = app_weak.upgrade() {
                app.set_settings_scheme(scheme);
                app.set_settings_variant(if *current_is_dark.borrow() {
                    "dark".into()
                } else {
                    "light".into()
                });
                if let Some(accent) = os_accent {
                    app.set_settings_accent(accent.to_hex().into());
                    app.set_settings_accent_is_system(true);
                }
            }
            apply_fn();
        });
    }

    {
        let current_scheme = current_scheme.clone();
        let current_is_dark = current_is_dark.clone();
        let theme_settings = theme_settings.clone();
        let apply_fn = apply_theme_fn.clone();
        let app_weak = app.as_weak();
        app.on_set_variant(move |variant_type| {
            let var = if variant_type == "origiri-rice-card" {
                *current_is_dark.borrow_mut() = true;
                "origiri-rice-card"
            } else {
                let is_dark = variant_type == "dark";
                *current_is_dark.borrow_mut() = is_dark;
                resolve_variant(&current_scheme.borrow(), is_dark)
            };
            theme_settings.borrow_mut().variant = var.to_string();
            if let Some(app) = app_weak.upgrade() {
                app.set_settings_variant(variant_type);
            }
            apply_fn();
        });
    }

    {
        let theme_settings = theme_settings.clone();
        let apply_fn = apply_theme_fn.clone();
        let app_weak = app.as_weak();
        app.on_set_accent(move |hex| {
            let hex_str = hex.as_str();
            let accent = if hex_str.is_empty() {
                None
            } else {
                RgbColor::from_hex(hex_str)
            };
            theme_settings.borrow_mut().accent = accent;
            if let Some(app) = app_weak.upgrade() {
                app.set_settings_accent(hex);
                app.set_settings_accent_is_system(false);
            }
            apply_fn();
        });
    }

    {
        let theme_settings = theme_settings.clone();
        let apply_fn = apply_theme_fn.clone();
        let app_weak = app.as_weak();
        app.on_set_accent_system(move || {
            // No-op when the OS has no single accent (e.g. macOS's
            // "Multicolor") -- keep whatever accent was already in effect
            // rather than clearing it.
            if let Some(accent) = origiri_theme::os::detect().accent {
                theme_settings.borrow_mut().accent = Some(accent);
                if let Some(app) = app_weak.upgrade() {
                    app.set_settings_accent(accent.to_hex().into());
                    app.set_settings_accent_is_system(true);
                }
                apply_fn();
            }
        });
    }

    {
        let theme_settings = theme_settings.clone();
        let apply_fn = apply_theme_fn.clone();
        let app_weak = app.as_weak();
        app.on_set_corner_radius(move |radius| {
            let r = match radius.as_str() {
                "none" => CornerRadius::Disabled,
                "small" => CornerRadius::Small,
                "medium" => CornerRadius::Medium,
                "large" => CornerRadius::Large,
                "full" => CornerRadius::Circle,
                _ => CornerRadius::Small,
            };
            theme_settings.borrow_mut().corner_radius = r;
            if let Some(app) = app_weak.upgrade() {
                app.set_settings_corner_radius(radius);
            }
            apply_fn();
        });
    }

    {
        let theme_settings = theme_settings.clone();
        let apply_fn = apply_theme_fn.clone();
        let app_weak = app.as_weak();
        app.on_set_border_width(move |width| {
            let w = match width.as_str() {
                "none" => BorderWidth::Disabled,
                "thin" => BorderWidth::Thin,
                "default" => BorderWidth::Default,
                "thick" => BorderWidth::Thick,
                _ => BorderWidth::Default,
            };
            theme_settings.borrow_mut().border_width = w;
            if let Some(app) = app_weak.upgrade() {
                app.set_settings_border_width(width);
            }
            apply_fn();
        });
    }

    {
        let theme_settings = theme_settings.clone();
        let apply_fn = apply_theme_fn.clone();
        let app_weak = app.as_weak();
        app.on_set_ui_scale(move |scale| {
            theme_settings.borrow_mut().ui_scale = scale;
            if let Some(app) = app_weak.upgrade() {
                app.set_settings_ui_scale(scale);
            }
            apply_fn();
        });
    }

    {
        let theme_settings = theme_settings.clone();
        let apply_fn = apply_theme_fn.clone();
        let app_weak = app.as_weak();
        app.on_set_anim_speed(move |speed| {
            let (speed_enum, enabled) = match speed.as_str() {
                "none" => (AnimationSpeed::Normal, false),
                "fast" => (AnimationSpeed::Fast, true),
                "normal" => (AnimationSpeed::Normal, true),
                "slow" => (AnimationSpeed::Slow, true),
                _ => (AnimationSpeed::Normal, true),
            };
            {
                let mut st = theme_settings.borrow_mut();
                st.animation_speed = speed_enum;
                st.animations_enabled = enabled;
            }
            if let Some(app) = app_weak.upgrade() {
                app.set_settings_anim_speed(speed);
            }
            apply_fn();
        });
    }

    {
        let current_scheme = current_scheme.clone();
        let current_is_dark = current_is_dark.clone();
        let theme_settings = theme_settings.clone();
        let apply_fn = apply_theme_fn.clone();
        let app_weak = app.as_weak();
        app.on_reset_settings_defaults(move || {
            *current_scheme.borrow_mut() = "origiri".to_string();
            *current_is_dark.borrow_mut() = true;
            *theme_settings.borrow_mut() = ThemeSettings::default();
            if let Some(app) = app_weak.upgrade() {
                app.set_settings_scheme("origiri".into());
                app.set_settings_variant("dark".into());
                app.set_settings_accent("".into());
                app.set_settings_accent_is_system(false);
                app.set_settings_corner_radius("small".into());
                app.set_settings_border_width("default".into());
                app.set_settings_ui_scale(1.0);
                app.set_settings_anim_speed("normal".into());
            }
            apply_fn();
        });
    }
}

struct KeyboardDemoState {
    preset_id: String,
    selected_key_id: Option<String>,
    sample_states: bool,
}

fn short_qmk_label(code: &str, fallback: Option<&str>) -> String {
    match code {
        "KC_NO" | "KC_TRNS" => String::new(),
        "KC_SPC" => "Spc".to_string(),
        "KC_BSPC" => "Bsp".to_string(),
        "KC_ENT" => "Ret".to_string(),
        "KC_TAB" => "Tab".to_string(),
        "KC_ESC" => "Esc".to_string(),
        "KC_CAPS" => "Caps".to_string(),
        "KC_LCTL" | "KC_RCTL" => "Ctrl".to_string(),
        "KC_LSFT" | "KC_RSFT" => "Shift".to_string(),
        "KC_LALT" | "KC_RALT" => "Alt".to_string(),
        "KC_LGUI" | "KC_RGUI" => "Gui".to_string(),
        "KC_DEL" => "Del".to_string(),
        "KC_MINS" => "-".to_string(),
        "KC_EQL" => "=".to_string(),
        "KC_LBRC" => "[".to_string(),
        "KC_RBRC" => "]".to_string(),
        "KC_BSLS" => "\\".to_string(),
        "KC_SCLN" => ";".to_string(),
        "KC_QUOT" => "'".to_string(),
        "KC_GRV" => "`".to_string(),
        "KC_COMM" => ",".to_string(),
        "KC_DOT" => ".".to_string(),
        "KC_SLSH" => "/".to_string(),
        "KC_INT1" => "Ro".to_string(),
        "KC_INT2" => "Kana".to_string(),
        "KC_INT3" => "Yen".to_string(),
        "KC_INT4" => "Henk".to_string(),
        "KC_INT5" => "Mhen".to_string(),
        _ => {
            if let Some(rest) = code.strip_prefix("KC_") {
                rest.to_string()
            } else if let Some(lbl) = fallback {
                lbl.to_string()
            } else {
                code.to_string()
            }
        }
    }
}

fn sample_key_decoration(code: &str) -> (&'static str, bool, bool) {
    match code {
        "KC_LCTL" | "KC_CAPS" => ("Esc", true, false),
        "KC_SPC" => ("Nav", true, false),
        "KC_ENT" => ("Sym", true, false),
        "KC_TAB" | "KC_LGUI" | "KC_RGUI" | "KC_RALT" | "KC_RCTL" | "KC_NO" => ("", false, true),
        _ => ("", false, false),
    }
}

fn sync_keyboard_view(state: &KeyboardDemoState, app: &AppWindow) {
    let presets = origiri_keyboard::builtin_presets();
    let preset = origiri_keyboard::find_builtin_preset(&state.preset_id).unwrap_or(&presets[0]);
    let layouts = match preset.parse_layouts() {
        Ok(l) if !l.is_empty() => l,
        _ => return,
    };
    let layout = &layouts[0];
    let keymap = preset.parse_keymap().ok();
    let base_layer = keymap
        .as_ref()
        .and_then(origiri_keyboard::QmkKeymapJson::base_layer);

    let mut selected_summary: Option<String> = None;
    let keys: Vec<KeyboardKey> = layout
        .keys
        .iter()
        .enumerate()
        .map(|(idx, geom)| {
            let id = format!("k{idx}");
            let code = base_layer
                .and_then(|layer| layer.get(idx))
                .map(String::as_str)
                .unwrap_or("");
            let label = if !code.is_empty() {
                short_qmk_label(code, geom.label.as_deref())
            } else {
                geom.label.clone().unwrap_or_else(|| format!("K{idx}"))
            };
            let (sub_label, highlighted, muted) = if state.sample_states {
                sample_key_decoration(code)
            } else {
                ("", false, false)
            };
            let selected = state.selected_key_id.as_deref() == Some(id.as_str());
            if selected {
                let code_info = if code.is_empty() {
                    String::new()
                } else {
                    format!(" [{code}]")
                };
                selected_summary = Some(format!(
                    "Selected {id}: \"{label}\"{code_info} at ({:.2}u, {:.2}u), size {:.2}u x {:.2}u",
                    geom.x, geom.y, geom.w, geom.h
                ));
            }
            KeyboardKey {
                id: SharedString::from(id),
                label: SharedString::from(label),
                sub_label: SharedString::from(sub_label),
                x: geom.x,
                y: geom.y,
                w: geom.w,
                h: geom.h,
                selected,
                highlighted,
                muted,
            }
        })
        .collect();

    app.set_keyboard_active_preset(SharedString::from(preset.id));
    app.set_keyboard_active_preset_name(SharedString::from(preset.display_name));
    app.set_keyboard_width_u(layout.width_u);
    app.set_keyboard_height_u(layout.height_u);
    app.set_keyboard_key_count(keys.len() as i32);
    app.set_keyboard_keys(ModelRc::from(Rc::new(VecModel::from(keys))));
    app.set_keyboard_selected_info(SharedString::from(selected_summary.unwrap_or_else(|| {
        format!(
            "{} ({} keys) - click any keycap to inspect it.",
            preset.display_name,
            layout.keys.len()
        )
    })));
}

fn setup_keyboard(app: &AppWindow) {
    let presets = origiri_keyboard::builtin_presets();
    let initial_id = presets
        .first()
        .map(|p| p.id.to_string())
        .unwrap_or_else(|| "corne_6col".to_string());

    let state = Rc::new(RefCell::new(KeyboardDemoState {
        preset_id: initial_id,
        selected_key_id: Some("k14".to_string()),
        sample_states: true,
    }));

    sync_keyboard_view(&state.borrow(), app);

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_keyboard_select_preset(move |preset_id| {
            let mut st = state.borrow_mut();
            st.preset_id = preset_id.to_string();
            st.selected_key_id = None;
            if let Some(app) = app_weak.upgrade() {
                sync_keyboard_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_keyboard_key_clicked(move |key_id| {
            let mut st = state.borrow_mut();
            let clicked = key_id.to_string();
            if st.selected_key_id.as_deref() == Some(clicked.as_str()) {
                st.selected_key_id = None;
            } else {
                st.selected_key_id = Some(clicked);
            }
            if let Some(app) = app_weak.upgrade() {
                sync_keyboard_view(&st, &app);
            }
        });
    }

    {
        let state = state.clone();
        let app_weak = app.as_weak();
        app.on_keyboard_toggle_sample_states(move |enabled| {
            let mut st = state.borrow_mut();
            st.sample_states = enabled;
            if let Some(app) = app_weak.upgrade() {
                sync_keyboard_view(&st, &app);
            }
        });
    }
}
