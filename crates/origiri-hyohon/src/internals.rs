//! The only module that reaches into `i-slint-core` (internal, pinned with
//! `=`): things neither the public API nor `ElementHandle` expose.

use i_slint_core::items::{
    BasicBorderRectangle, BorderRectangle, FocusScope, TextInput, TouchArea,
};
use i_slint_core::window::WindowInner;

/// The item holding keyboard focus.
pub(crate) struct FocusedItem {
    /// Window-coordinate rect `(x, y, width, height)`, computed with the
    /// same absolute-position function as `ElementHandle`, so it matches
    /// element snapshots exactly.
    pub rect: (f32, f32, f32, f32),
    /// `(type name, qualified id)` of every element merged into the item
    /// (empty without debug info).
    pub elements: Vec<(String, String)>,
}

/// The item that actually holds keyboard focus.
///
/// `WindowInner::focus_item` alone is not proof: Tab navigation publishes
/// each candidate there before asking it, so when nothing accepts, the last
/// candidate (e.g. a `TouchArea`) lingers. Only an item whose own
/// `has-focus` is true counts.
pub(crate) fn focused_item(window: &slint::Window) -> Option<FocusedItem> {
    let item = WindowInner::from_pub(window)
        .focus_item
        .borrow()
        .upgrade()?;
    let has_focus = item
        .downcast::<FocusScope>()
        .map(|f| f.as_pin_ref().has_focus())
        .or_else(|| {
            item.downcast::<TextInput>()
                .map(|t| t.as_pin_ref().has_focus())
        })
        .unwrap_or(false);
    if !has_focus {
        return None;
    }
    let elements = (0..item.element_count().unwrap_or(0))
        .filter_map(|i| item.element_type_names_and_ids(i)?.into_iter().next())
        .map(|(type_name, id)| (type_name.to_string(), id.to_string()))
        .collect();
    let size = item.geometry().size;
    let position = i_slint_core::builtin_functions::item_absolute_position(item);
    Some(FocusedItem {
        rect: (position.x, position.y, size.width, size.height),
        elements,
    })
}

/// Window-coordinate rect `(x, y, width, height)`.
pub(crate) type Rect = (f32, f32, f32, f32);

/// An item, the elements merged into it, and the clip its ancestors impose.
/// `rect` and `clip` are in the coordinates `item_absolute_position` (and so
/// `ElementHandle`) reports: window coordinates for the window's own tree,
/// popup-local ones inside a popup. `offset` maps them to the window.
pub(crate) struct ItemClip {
    pub rect: Rect,
    pub elements: Vec<(String, String)>,
    /// Intersection of every clipping ancestor's rect; `None` if no
    /// ancestor clips.
    pub clip: Option<Rect>,
    /// Added to `rect`/`clip` to get window coordinates: zero for the
    /// window's own tree, the popup's position for items inside a popup.
    pub offset: (f32, f32),
    /// `(enabled, pressed)` when the item is a `TouchArea`.
    pub touch: Option<(bool, bool)>,
    /// Border width when the item draws a border (a visible color).
    pub border: Option<f32>,
}

/// Clips for every visible item of the window's component and of every
/// open child-window popup, the way the renderer applies them (`clip:
/// true`, Flickable viewports, ...). Transforms (rotation, scale) are
/// ignored.
pub(crate) fn item_clips(window: &slint::Window) -> Vec<ItemClip> {
    use i_slint_core::item_tree::ItemRc;
    use i_slint_core::window::PopupWindowLocation;

    let inner = WindowInner::from_pub(window);
    let mut out = Vec::new();
    walk_tree(ItemRc::new_root(inner.component()), (0.0, 0.0), &mut out);
    for popup in inner.active_popups().iter() {
        // A popup in its own top-level window has no place in this window.
        if let PopupWindowLocation::ChildWindow(at) = &popup.location {
            walk_tree(
                ItemRc::new_root(popup.component.clone()),
                (at.x, at.y),
                &mut out,
            );
        }
    }
    out
}

fn walk_tree(root: i_slint_core::item_tree::ItemRc, offset: (f32, f32), out: &mut Vec<ItemClip>) {
    use i_slint_core::item_tree::{ItemRc, ParentItemTraversalMode};
    use std::ops::ControlFlow;

    let absolute = |item: &ItemRc| -> Rect {
        let size = item.geometry().size;
        let p = i_slint_core::builtin_functions::item_absolute_position(item.clone());
        (p.x, p.y, size.width, size.height)
    };
    let mut visit = |item: &ItemRc| {
        if !item.is_visible() {
            return ControlFlow::<()>::Continue(());
        }
        let mut clip: Option<Rect> = None;
        let mut ancestor = item.parent_item(ParentItemTraversalMode::StopAtPopups);
        while let Some(a) = ancestor {
            if a.borrow().as_ref().clips_children() {
                let r = absolute(&a);
                clip = Some(match clip {
                    Some(c) => intersect(c, r),
                    None => r,
                });
            }
            ancestor = a.parent_item(ParentItemTraversalMode::StopAtPopups);
        }
        let elements = (0..item.element_count().unwrap_or(0))
            .filter_map(|i| item.element_type_names_and_ids(i)?.into_iter().next())
            .map(|(t, id)| (t.to_string(), id.to_string()))
            .collect();
        let touch = item.downcast::<TouchArea>().map(|t| {
            let t = t.as_pin_ref();
            (t.enabled(), t.pressed())
        });
        let visible = |b: i_slint_core::Brush| !b.is_transparent();
        let border = item
            .downcast::<BorderRectangle>()
            .map(|r| {
                let r = r.as_pin_ref();
                (r.border_width().get(), visible(r.border_color()))
            })
            .or_else(|| {
                item.downcast::<BasicBorderRectangle>().map(|r| {
                    let r = r.as_pin_ref();
                    (r.border_width().get(), visible(r.border_color()))
                })
            })
            .filter(|&(width, shown)| width > 0.0 && shown)
            .map(|(width, _)| width);
        out.push(ItemClip {
            rect: absolute(item),
            elements,
            clip,
            offset,
            touch,
            border,
        });
        ControlFlow::Continue(())
    };
    let _ = visit(&root);
    // Popups are walked separately (with their own offset).
    root.visit_descendants(|item| visit(item));
}

/// Intersection of two rects (zero-sized when they do not overlap).
pub(crate) fn intersect(a: Rect, b: Rect) -> Rect {
    let x = a.0.max(b.0);
    let y = a.1.max(b.1);
    let right = (a.0 + a.2).min(b.0 + b.2);
    let bottom = (a.1 + a.3).min(b.1 + b.3);
    (x, y, (right - x).max(0.0), (bottom - y).max(0.0))
}

/// The root element of every open popup: `(type name, qualified id, rect)`.
/// `ElementHandle::visit_descendants` walks into popups but never yields
/// their root element, which is the one carrying the popup component's own
/// type name (`ModalDialog`, ...).
pub(crate) fn popup_roots(window: &slint::Window) -> Vec<(String, String, Rect)> {
    use i_slint_core::item_tree::ItemRc;

    WindowInner::from_pub(window)
        .active_popups()
        .iter()
        .filter_map(|popup| {
            let item = ItemRc::new_root(popup.component.clone());
            let (type_name, id) = item.element_type_names_and_ids(0)?.into_iter().next()?;
            let size = item.geometry().size;
            let p = i_slint_core::builtin_functions::item_absolute_position(item);
            Some((
                type_name.to_string(),
                id.to_string(),
                (p.x, p.y, size.width, size.height),
            ))
        })
        .collect()
}

/// The minimum height the window's content needs right now (for its current
/// width, where the layout supports height-for-width, e.g. wrapping text).
pub(crate) fn content_min_height(window: &slint::Window) -> f32 {
    let component = WindowInner::from_pub(window).component();
    let component = i_slint_core::item_tree::ItemTreeRc::borrow_pin(&component);
    component
        .as_ref()
        .layout_info(i_slint_core::layout::Orientation::Vertical)
        .min
}
