//! Observations: checks that run over every frame (and once over the whole
//! suite), producing findings.

mod accessibility;
mod centered;
mod contained;
mod coverage;
mod crisp_borders;
mod determinism;
mod diagnostics;
mod focus_visible;
mod golden;
mod hit_target;
mod layout_neutral;
mod overflow;
mod press;
mod symmetric_padding;

use std::path::Path;

pub use accessibility::Accessibility;
pub use centered::Centered;
pub use contained::Contained;
pub use coverage::Coverage;
pub use crisp_borders::CrispBorders;
pub use determinism::Determinism;
pub use diagnostics::Diagnostics;
pub use focus_visible::FocusVisible;
pub use golden::{GeometryGolden, PixelGolden, UPDATE_ENV as UPDATE_GOLDEN_ENV};
pub use hit_target::HitTarget;
pub use layout_neutral::LayoutNeutral;
pub use overflow::Overflow;
pub use press::PressReaches;
pub use symmetric_padding::SymmetricPadding;

use crate::frame::Frame;
use crate::specimen::{DiagnosticRecord, Specimen};

/// A check over frames and/or the whole suite. Observations travel to the
/// per-file worker threads, hence `Send`.
pub trait Observation: Send + Sync {
    /// Rule name, used as the finding's rule and in baselines.
    fn rule(&self) -> &'static str;

    /// Called once per captured frame. Specimen files run in parallel, so
    /// frames of different files arrive from different threads (frames of
    /// one file arrive in order, on one thread): keep state behind atomics
    /// or locks.
    fn observe(&self, _frame: &Frame<'_>, _findings: &mut Findings<'_>) {}

    /// Called once after every frame was observed.
    fn finish(&mut self, _suite: &Suite<'_>, _findings: &mut Findings<'_>) {}
}

/// The observations every suite should run: compiler diagnostics, overflow
/// out of the window, render determinism, accessibility basics, hit-target
/// size, visible focus (needs the `Interaction::Focused` probe), and presses
/// reaching their target (needs `Interaction::Pressed`), and sharp borders.
///
/// Each is configurable with struct update syntax:
///
/// ```
/// use origiri_hyohon::observe::{self, Standard};
///
/// let observations = Standard {
///     hit_target: observe::HitTarget::default().exempt(["ResizeEdges"]),
///     ..Standard::default()
/// };
/// ```
#[derive(Default)]
pub struct Standard {
    pub diagnostics: Diagnostics,
    pub overflow: Overflow,
    pub determinism: Determinism,
    pub accessibility: Accessibility,
    pub hit_target: HitTarget,
    pub focus_visible: FocusVisible,
    pub press_reaches: PressReaches,
    pub crisp_borders: CrispBorders,
}

impl IntoIterator for Standard {
    type Item = Box<dyn Observation>;
    type IntoIter = std::vec::IntoIter<Box<dyn Observation>>;

    fn into_iter(self) -> Self::IntoIter {
        let observations: Vec<Box<dyn Observation>> = vec![
            Box::new(self.diagnostics),
            Box::new(self.overflow),
            Box::new(self.determinism),
            Box::new(self.accessibility),
            Box::new(self.hit_target),
            Box::new(self.focus_visible),
            Box::new(self.press_reaches),
            Box::new(self.crisp_borders),
        ];
        observations.into_iter()
    }
}

/// [`Standard`] with every observation at its defaults.
pub fn standard() -> Standard {
    Standard::default()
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

/// Locks `m`, ignoring poisoning: a panicking frame is reported as such,
/// and the state it may have half-written is plain bookkeeping.
pub(crate) fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}
