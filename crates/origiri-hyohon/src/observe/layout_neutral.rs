use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use slint::LogicalSize;

use super::{Findings, Observation, Suite, lock};
use crate::frame::Frame;

/// Declared layout neutrality: an arg that must not change how much room
/// the specimen asks for -- an overlay badge, a checked state, a hover-only
/// decoration. In every edge-case frame of a declared arg, the specimen's
/// natural size (its preferred size within min/max) must equal the base
/// frame's.
///
/// A declaration names a specimen prefix and an arg; one that matched no
/// edge-case frame in the whole run is reported (a renamed arg, or a
/// specimen that no longer has it).
///
/// ```
/// use origiri_hyohon::observe::LayoutNeutral;
///
/// let neutral = LayoutNeutral::default()
///     .arg("ActionButton", "badge-text")
///     .arg("DetailToggleButton", "checked");
/// ```
#[derive(Default)]
pub struct LayoutNeutral {
    /// Allowed size difference, logical px.
    pub tolerance: f32,
    rules: Vec<Rule>,
    /// Natural size of each matrix frame, by key.
    base: Mutex<HashMap<String, LogicalSize>>,
}

struct Rule {
    specimen: String,
    arg: String,
    matched: AtomicUsize,
}

impl LayoutNeutral {
    /// `arg` of specimens whose name starts with `specimen` is layout
    /// neutral.
    pub fn arg(mut self, specimen: impl Into<String>, arg: impl Into<String>) -> Self {
        self.rules.push(Rule {
            specimen: specimen.into(),
            arg: arg.into(),
            matched: AtomicUsize::new(0),
        });
        self
    }
}

impl Observation for LayoutNeutral {
    fn rule(&self) -> &'static str {
        "layout-neutral"
    }

    fn observe(&self, frame: &Frame<'_>, findings: &mut Findings<'_>) {
        let natural = frame.stage().natural_size();
        let Some(edge) = &frame.edge_case else {
            if frame.probe.is_none() {
                lock(&self.base).insert(frame.key.clone(), natural);
            }
            return;
        };
        let specimen = &frame.specimen.name;
        let Some(rule) = self
            .rules
            .iter()
            .find(|r| specimen.starts_with(r.specimen.as_str()) && r.arg == edge.arg)
        else {
            return;
        };
        let Some(base) = lock(&self.base).get(&frame.base_key).copied() else {
            return;
        };
        rule.matched.fetch_add(1, Ordering::Relaxed);
        let tolerance = self.tolerance.max(0.01);
        if (natural.width - base.width).abs() > tolerance
            || (natural.height - base.height).abs() > tolerance
        {
            findings.report(
                frame.key.clone(),
                format!(
                    "`{}` is declared layout neutral, but the natural size went from {}x{} to {}x{}",
                    edge.arg, base.width, base.height, natural.width, natural.height
                ),
            );
        }
    }

    fn finish(&mut self, suite: &Suite<'_>, findings: &mut Findings<'_>) {
        if suite.filtered {
            return;
        }
        for rule in self
            .rules
            .iter()
            .filter(|r| r.matched.load(Ordering::Relaxed) == 0)
        {
            findings.report(
                format!("unmatched/{}/{}", rule.specimen, rule.arg),
                format!(
                    "no edge-case frame of `{}` in a `{}*` specimen",
                    rule.arg, rule.specimen
                ),
            );
        }
    }
}
