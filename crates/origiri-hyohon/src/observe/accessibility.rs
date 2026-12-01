use super::{Findings, Observation};
use crate::element::{FOCUSABLE_TYPES, POINTER_TYPES};
use crate::frame::Frame;

/// Roles a user operates; they need an `accessible-label` to be announced.
const INTERACTIVE_ROLES: &[&str] = &[
    "Button",
    "Checkbox",
    "Combobox",
    "Slider",
    "Spinbox",
    "Tab",
    "TextInput",
    "Switch",
    "ListItem",
    "RadioButton",
];

/// Accessibility basics, checked on primary frames (they do not vary with
/// theme or scale):
///
/// - every interactive element (`TouchArea`, `FocusScope`, `TextInput`) has
///   an `accessible-role`: on itself, on an element around it, or -- for a
///   target that only widens a control's hit area (a field's TouchArea
///   around its TextInput) -- on an interactive-role element inside it;
/// - every element with an interactive role has an `accessible-label`;
/// - every pointer target can be operated from the keyboard too: it
///   overlaps a focusable element, or it is part of a keyboard-operable
///   widget -- inside an interactive-role element that contains a focusable
///   one (a spinbox's step arrows: one Tab stop, arrow keys). A disabled
///   widget still has its `FocusScope`, so disabled states are not flagged.
///
/// Drag-only affordances (resize edges, splitter grips, rubber-band areas)
/// are pointer-only by design -- the keyboard reaches their function some
/// other way. Declare them with [`Accessibility::pointer_only`] instead of
/// baselining them: the baseline is for problems to fix.
#[derive(Default)]
pub struct Accessibility {
    pointer_only: Vec<String>,
}

impl Accessibility {
    /// Exempts pointer targets from the role and keyboard checks. Each entry
    /// is an element label (`PaneHost::grip`) or a component name
    /// (`ResizeEdges`, covering every `ResizeEdges::...` element).
    pub fn pointer_only(mut self, entries: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        self.pointer_only
            .extend(entries.into_iter().map(|e| e.as_ref().to_string()));
        self
    }

    fn is_pointer_only(&self, label: &str) -> bool {
        self.pointer_only.iter().any(|entry| {
            label == entry
                || label
                    .strip_prefix(entry.as_str())
                    .is_some_and(|rest| rest.starts_with("::"))
        })
    }
}

impl Observation for Accessibility {
    fn rule(&self) -> &'static str {
        "accessibility"
    }

    fn observe(&mut self, frame: &Frame<'_>, findings: &mut Findings<'_>) {
        if !frame.primary {
            return;
        }
        let specimen = &frame.specimen.name;
        // Geometry is compared on what clipping ancestors leave visible: a
        // tile scrolled half out of its list still overlaps the list's
        // FocusScope where it can be seen. Fully clipped elements are skipped.
        let visible = || {
            frame.elements.iter().filter(|e| {
                let (_, _, w, h) = e.visible_rect();
                !e.is_empty() && w > 0.0 && h > 0.0
            })
        };
        let contains = |outer: &crate::ElementSnapshot, inner: &crate::ElementSnapshot| {
            crate::element::rect_contains(outer.visible_rect(), inner.visible_rect())
        };
        let has_interactive_role = |e: &&crate::ElementSnapshot| {
            e.accessible_role
                .as_deref()
                .is_some_and(|r| INTERACTIVE_ROLES.contains(&r))
        };
        let is_focusable = |e: &&crate::ElementSnapshot| FOCUSABLE_TYPES.iter().any(|t| e.is_a(t));
        for e in visible()
            .filter(|e| e.is_interactive())
            .filter(|e| !self.is_pointer_only(&e.label))
        {
            let has_role = visible().any(|o| {
                o.accessible_role.as_deref().is_some_and(|r| r != "Text") && contains(o, e)
            }) || visible()
                .filter(has_interactive_role)
                .any(|o| contains(e, o));
            if !has_role {
                findings.report(
                    format!("{specimen}/{}/no-role", e.label),
                    format!(
                        "{} `{}` is interactive, but neither it nor an element around it \
                         sets `accessible-role`",
                        e.type_name, e.label
                    ),
                );
            }
        }
        for e in visible()
            .filter(|e| POINTER_TYPES.iter().any(|t| e.is_a(t)))
            .filter(|e| !self.is_pointer_only(&e.label))
        {
            let overlaps_focusable = visible()
                .filter(is_focusable)
                .any(|f| contains(f, e) || contains(e, f));
            let inside_operable_widget = visible()
                .filter(has_interactive_role)
                .filter(|w| contains(w, e))
                .any(|w| visible().filter(is_focusable).any(|f| contains(w, f)));
            let keyboard_reachable = overlaps_focusable || inside_operable_widget;
            if !keyboard_reachable {
                findings.report(
                    format!("{specimen}/{}/no-keyboard", e.label),
                    format!(
                        "pointer target `{}` has no focusable element over it: it cannot \
                         be operated from the keyboard",
                        e.label
                    ),
                );
            }
        }
        for e in visible() {
            let interactive_role = e
                .accessible_role
                .as_deref()
                .filter(|r| INTERACTIVE_ROLES.contains(r));
            if let Some(role) = interactive_role
                && e.accessible_label.is_none()
            {
                findings.report(
                    format!("{specimen}/{}/no-label", e.label),
                    format!("`{}` has role {role} but no `accessible-label`", e.label),
                );
            }
        }
    }
}
