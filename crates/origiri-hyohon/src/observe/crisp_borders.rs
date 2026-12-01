use std::collections::BTreeSet;
use std::sync::Mutex;

use super::{Findings, Observation, lock};
use crate::frame::Frame;

/// Borders render sharp: at whole-number scale factors, every element that
/// draws a border has a border width and a top-left corner on whole
/// physical pixels. Otherwise the renderer blends the border into the
/// pixels around it (a 1.5px focus border, a box at y = 10.5) and it reads
/// as blurred.
///
/// Fractional scale factors cannot keep every edge whole and are skipped;
/// so are edge-case frames. One finding per specimen and element.
#[derive(Default)]
pub struct CrispBorders {
    reported: Mutex<BTreeSet<String>>,
}

/// Distance from the nearest whole number.
fn off_grid(v: f32) -> f32 {
    (v - v.round()).abs()
}

impl Observation for CrispBorders {
    fn rule(&self) -> &'static str {
        "crisp-borders"
    }

    fn observe(&self, frame: &Frame<'_>, findings: &mut Findings<'_>) {
        const EPS: f32 = 0.01;
        let scale = frame.scale;
        if off_grid(scale) > EPS || frame.edge_case.is_some() {
            return;
        }
        for e in &frame.elements {
            let Some(width) = e.border_width else {
                continue;
            };
            if e.is_empty() || e.opacity <= 0.0 {
                continue;
            }
            let mut problems = Vec::new();
            if off_grid(width * scale) > EPS {
                problems.push(format!("border width {width}px"));
            }
            if off_grid(e.x * scale) > EPS || off_grid(e.y * scale) > EPS {
                problems.push(format!("top-left corner at ({}, {})", e.x, e.y));
            }
            if problems.is_empty() {
                continue;
            }
            let key = format!("{}/{}", frame.specimen.name, e.label);
            if lock(&self.reported).insert(key.clone()) {
                findings.report(
                    key,
                    format!(
                        "`{}` draws a blurred border at x{scale} ({}): not on whole pixels",
                        e.label,
                        problems.join(", ")
                    ),
                );
            }
        }
    }
}
