use super::{Findings, Observation};
use crate::frame::Frame;

/// How many overflowing elements a finding lists by name.
const LISTED: usize = 5;

/// Item types that only take input and draw nothing.
const INPUT_ONLY: &[&str] = &["TouchArea", "FocusScope"];

/// Reports frames whose visible elements extend outside the window: one
/// finding per frame (keyed by the frame), listing the elements. Parts that
/// a clipping ancestor (`clip: true`, a Flickable) hides do not count, nor
/// do input-only items that draw nothing (`TouchArea`, `FocusScope`): a
/// click-away layer is meant to cover more than the window.
pub struct Overflow {
    /// Allowed overshoot in logical px (absorbs float noise).
    pub tolerance: f32,
}

impl Default for Overflow {
    fn default() -> Self {
        Self { tolerance: 0.5 }
    }
}

impl Observation for Overflow {
    fn rule(&self) -> &'static str {
        "overflow"
    }

    fn observe(&mut self, frame: &Frame<'_>, findings: &mut Findings<'_>) {
        let (w, h) = (frame.size.width, frame.size.height);
        let t = self.tolerance;
        let overflowing: Vec<String> = frame
            .elements
            .iter()
            .filter(|e| !e.is_empty() && e.opacity > 0.0)
            .filter(|e| !INPUT_ONLY.iter().any(|t| e.type_name == *t))
            // Only what clipping ancestors leave visible can overflow.
            .filter(|e| {
                let (x, y, vw, vh) = e.visible_rect();
                vw > 0.0 && vh > 0.0 && (x < -t || y < -t || x + vw > w + t || y + vh > h + t)
            })
            .map(|e| format!("{} at ({}, {}) {}x{}", e.label, e.x, e.y, e.width, e.height))
            .collect();
        if overflowing.is_empty() {
            return;
        }
        let mut message = format!(
            "{} element(s) overflow the {w}x{h} window: {}",
            overflowing.len(),
            overflowing[..overflowing.len().min(LISTED)].join("; ")
        );
        if overflowing.len() > LISTED {
            message.push_str(&format!("; (+{} more)", overflowing.len() - LISTED));
        }
        findings.report(frame.key.clone(), message);
    }
}
