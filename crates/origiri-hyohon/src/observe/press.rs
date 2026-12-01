use super::{Findings, Observation};
use crate::condition::Condition;
use crate::frame::Frame;
use crate::interaction::{Interaction, pointer_target};

/// A press must reach a `TouchArea`. On frames of the
/// [`Interaction::Pressed`] probe (a press at the center of the first
/// pointer target), when an enabled `TouchArea` lies under that point, some
/// `TouchArea` must now be pressed.
///
/// A `TextInput` under the point that took focus counts too: it handles the
/// pointer itself (placing the cursor), above a field's background
/// `TouchArea`.
///
/// When none is, something above took the press. The classic case is a
/// `FocusScope` laid over (or inside) the `TouchArea` with
/// `focus-on-click` left on: it takes focus on the first press and
/// consumes it, so every click needs two.
#[derive(Default)]
pub struct PressReaches;

impl Observation for PressReaches {
    fn rule(&self) -> &'static str {
        "press-reaches"
    }

    fn observe(&mut self, frame: &Frame<'_>, findings: &mut Findings<'_>) {
        if frame.probe.as_deref() != Some(Interaction::Pressed.label().as_str()) {
            return;
        }
        let Some(target) = pointer_target(&frame.elements) else {
            return;
        };
        let (px, py) = target.center();
        let under_point = |e: &&crate::ElementSnapshot| {
            let (x, y, w, h) = e.visible_rect();
            px >= x && px < x + w && py >= y && py < y + h
        };
        let reachable = frame
            .elements
            .iter()
            .filter(under_point)
            .any(|e| e.touch.is_some_and(|t| t.enabled));
        let pressed = frame
            .elements
            .iter()
            .any(|e| e.touch.is_some_and(|t| t.pressed));
        let text_input_took_it = frame
            .elements
            .iter()
            .filter(under_point)
            .any(|e| e.focused && e.is_a("TextInput"));
        if !reachable || pressed || text_input_took_it {
            return;
        }
        let taken_by = frame
            .elements
            .iter()
            .find(|e| e.focused)
            .map(|e| format!("; `{}` took focus instead", e.label))
            .unwrap_or_default();
        findings.report(
            frame.key_for(&target.label),
            format!(
                "a press on `{}` at ({px}, {py}) reached no TouchArea{taken_by} (a FocusScope with `focus-on-click` over it swallows the first click)",
                target.label
            ),
        );
    }
}
