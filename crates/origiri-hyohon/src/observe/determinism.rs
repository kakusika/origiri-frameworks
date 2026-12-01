use super::{Findings, Observation};
use crate::frame::Frame;

/// Renders every frame a second time and reports any pixel difference
/// (unsettled animations, timers, or order-dependent state). A frame whose
/// animation never ends is reported as such: it cannot be deterministic,
/// though its golden still is (each file's clock starts at zero).
pub struct Determinism;

impl Observation for Determinism {
    fn rule(&self) -> &'static str {
        "determinism"
    }

    fn observe(&mut self, frame: &Frame<'_>, findings: &mut Findings<'_>) {
        let again = frame.stage().render();
        match frame.pixels.diff(&again) {
            Some(d) if d.differing == 0 => {}
            Some(d) => {
                let cause = if frame.stage().window().has_active_animations() {
                    "an animation never settles: "
                } else {
                    ""
                };
                findings.report(
                    frame.key.clone(),
                    format!(
                        "{cause}a second render differs in {}/{} pixels (max channel delta {})",
                        d.differing, d.total, d.max_channel_delta
                    ),
                )
            }
            None => findings.report(frame.key.clone(), "a second render changed the frame size"),
        }
    }
}
