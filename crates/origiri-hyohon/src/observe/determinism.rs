use super::{Findings, Observation};
use crate::frame::{Frame, Pixels};

/// Renders every frame a second time and reports any pixel difference
/// (unsettled animations, timers, or order-dependent state). A frame whose
/// animation never ends is reported as such: it cannot be deterministic,
/// though its golden still is (each file's clock starts at zero).
///
/// Elements that animate for as long as they are shown (an indeterminate
/// progress bar) are declared with [`Determinism::animated`]: pixels inside
/// them may change, everything around them is still checked.
#[derive(Default)]
pub struct Determinism {
    animated: Vec<String>,
}

impl Determinism {
    /// Declares elements, by qualified id or type, whose own area may change
    /// between renders.
    pub fn animated(mut self, selectors: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.animated.extend(selectors.into_iter().map(Into::into));
        self
    }

    /// Physical-pixel rects of the declared animated elements in `frame`.
    fn animated_rects(&self, frame: &Frame<'_>) -> Vec<(u32, u32, u32, u32)> {
        let scale = frame.scale;
        frame
            .elements
            .iter()
            .filter(|e| self.animated.iter().any(|s| e.matches(s)))
            .map(|e| {
                let (x, y, w, h) = e.visible_rect();
                let x0 = (x * scale).floor().max(0.0) as u32;
                let y0 = (y * scale).floor().max(0.0) as u32;
                let x1 = ((x + w) * scale).ceil().max(0.0) as u32;
                let y1 = ((y + h) * scale).ceil().max(0.0) as u32;
                (x0, y0, x1, y1)
            })
            .collect()
    }
}

/// Pixels that differ outside `masked` rects: (count, max channel delta).
fn differing_outside(a: &Pixels, b: &Pixels, masked: &[(u32, u32, u32, u32)]) -> (usize, u8) {
    let mut differing = 0;
    let mut max_delta = 0;
    for (i, (p, q)) in a.data.iter().zip(&b.data).enumerate() {
        if p == q {
            continue;
        }
        let (x, y) = (i as u32 % a.width, i as u32 / a.width);
        if masked
            .iter()
            .any(|&(x0, y0, x1, y1)| x >= x0 && x < x1 && y >= y0 && y < y1)
        {
            continue;
        }
        differing += 1;
        max_delta = max_delta
            .max(p.r.abs_diff(q.r))
            .max(p.g.abs_diff(q.g))
            .max(p.b.abs_diff(q.b));
    }
    (differing, max_delta)
}

impl Observation for Determinism {
    fn rule(&self) -> &'static str {
        "determinism"
    }

    fn observe(&mut self, frame: &Frame<'_>, findings: &mut Findings<'_>) {
        let again = frame.stage().render();
        if (again.width, again.height) != (frame.pixels.width, frame.pixels.height) {
            findings.report(frame.key.clone(), "a second render changed the frame size");
            return;
        }
        let masked = self.animated_rects(frame);
        let (differing, max_delta) = differing_outside(&frame.pixels, &again, &masked);
        if differing == 0 {
            return;
        }
        let cause = if frame.stage().window().has_active_animations() {
            "an animation never settles: "
        } else {
            ""
        };
        findings.report(
            frame.key.clone(),
            format!(
                "{cause}a second render differs in {differing}/{} pixels (max channel delta {max_delta})",
                frame.pixels.data.len()
            ),
        );
    }
}
