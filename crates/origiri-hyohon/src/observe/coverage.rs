use std::collections::HashSet;

use super::{Findings, Observation, Suite};
use crate::frame::Frame;

/// Reports required components that no specimen frame renders.
///
/// Pair it with `origiri_hyohon_lint::exported_components` to require a
/// specimen for every component a library exports. Skipped on filtered
/// runs, where most components are legitimately absent.
pub struct Coverage {
    required: Vec<String>,
    seen: HashSet<String>,
}

impl Coverage {
    pub fn new(required: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            required: required.into_iter().map(Into::into).collect(),
            seen: HashSet::new(),
        }
    }
}

impl Observation for Coverage {
    fn rule(&self) -> &'static str {
        "coverage"
    }

    fn observe(&mut self, frame: &Frame<'_>, _findings: &mut Findings<'_>) {
        self.seen
            .extend(frame.elements.iter().map(|e| e.type_name.clone()));
    }

    fn finish(&mut self, suite: &Suite<'_>, findings: &mut Findings<'_>) {
        if suite.filtered {
            return;
        }
        for name in &self.required {
            if !self.seen.contains(name) {
                findings.report(name.clone(), format!("no specimen renders `{name}`"));
            }
        }
    }
}
