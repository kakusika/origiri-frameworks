//! Observations: checks that run over every frame (and once over the whole
//! suite), producing findings.

mod accessibility;
mod centered;
mod coverage;
mod determinism;
mod diagnostics;
mod focus_visible;
mod golden;
mod hit_target;
mod overflow;

use std::path::Path;

pub use accessibility::Accessibility;
pub use centered::Centered;
pub use coverage::Coverage;
pub use determinism::Determinism;
pub use diagnostics::Diagnostics;
pub use focus_visible::FocusVisible;
pub use golden::{GeometryGolden, PixelGolden, UPDATE_ENV as UPDATE_GOLDEN_ENV};
pub use hit_target::HitTarget;
pub use overflow::Overflow;

use crate::frame::Frame;
use crate::specimen::{DiagnosticRecord, Specimen};

/// A check over frames and/or the whole suite. Observations travel to the
/// per-file worker threads, hence `Send`.
pub trait Observation: Send {
    /// Rule name, used as the finding's rule and in baselines.
    fn rule(&self) -> &'static str;

    /// Called once per captured frame.
    fn observe(&mut self, _frame: &Frame<'_>, _findings: &mut Findings<'_>) {}

    /// Called once after every frame was observed.
    fn finish(&mut self, _suite: &Suite<'_>, _findings: &mut Findings<'_>) {}
}

/// The observations every suite should run: compiler diagnostics, overflow
/// out of the window, render determinism, accessibility basics, hit-target
/// size, and visible focus (the last needs the `Interaction::Focused` probe).
pub fn standard() -> Vec<Box<dyn Observation>> {
    standard_with(Accessibility::default())
}

/// [`standard`] with a configured accessibility check (e.g. pointer-only
/// affordances declared).
pub fn standard_with(accessibility: Accessibility) -> Vec<Box<dyn Observation>> {
    vec![
        Box::new(Diagnostics),
        Box::new(Overflow::default()),
        Box::new(Determinism),
        Box::new(accessibility),
        Box::new(HitTarget::default()),
        Box::new(FocusVisible::default()),
    ]
}

/// One problem found by an observation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub rule: String,
    /// Stable identity of the problem (what a baseline entry matches).
    pub key: String,
    pub message: String,
}

/// Sink for one observation's findings.
pub struct Findings<'a> {
    rule: &'static str,
    out: &'a mut Vec<Finding>,
}

impl<'a> Findings<'a> {
    pub(crate) fn new(rule: &'static str, out: &'a mut Vec<Finding>) -> Self {
        Self { rule, out }
    }

    /// Records a finding. Keys are kept single-line (baselines are
    /// line-based): line breaks become spaces.
    pub fn report(&mut self, key: impl Into<String>, message: impl Into<String>) {
        let key: String = key.into().split(['\n', '\r']).collect::<Vec<_>>().join(" ");
        self.out.push(Finding {
            rule: self.rule.to_string(),
            key,
            message: message.into(),
        });
    }
}

/// What the whole run saw, for suite-level checks.
pub struct Suite<'a> {
    pub root: &'a Path,
    pub specimens: &'a [Specimen],
    pub diagnostics: &'a [DiagnosticRecord],
    /// Keys of every captured frame, in capture order.
    pub frame_keys: &'a [String],
    /// True when `HYOHON_FILTER` restricted the run: suite-wide conclusions
    /// (stale goldens, coverage) must not be drawn from a partial run.
    pub filtered: bool,
}
