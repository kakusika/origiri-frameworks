use std::collections::HashMap;
use std::sync::Mutex;

use super::{Findings, Observation, lock};
use crate::frame::{Frame, Pixels};

/// On `focus` probe frames (see `Interaction::Focused`): when Tab moved
/// focus to an element but the frame is pixel-identical to its base frame,
/// the focus is invisible (WCAG 2.4.7).
///
/// Says nothing when Tab focused nothing: that is legitimate for disabled
/// widgets, and not knowable as a defect from pixels alone.
#[derive(Default)]
pub struct FocusVisible {
    bases: Mutex<HashMap<String, Pixels>>,
}

impl Observation for FocusVisible {
    fn rule(&self) -> &'static str {
        "focus-visible"
    }

    fn observe(&self, frame: &Frame<'_>, findings: &mut Findings<'_>) {
        if frame.probe.is_none() && frame.edge_case.is_none() {
            lock(&self.bases).insert(frame.key.clone(), frame.pixels.clone());
            return;
        }
        if frame.probe.as_deref() != Some("focus") {
            return;
        }
        let Some(focused) = frame.elements.iter().find(|e| e.focused) else {
            return;
        };
        if lock(&self.bases).get(&frame.base_key) == Some(&frame.pixels) {
            findings.report(
                frame.specimen.name.clone(),
                format!(
                    "Tab focuses {} `{}`, but nothing visibly changes",
                    focused.type_name, focused.label
                ),
            );
        }
    }
}
