use std::collections::HashSet;
use std::sync::Mutex;

use super::{Findings, Observation, Suite, lock};
use crate::frame::Frame;

/// Reports required components that no specimen frame renders.
///
/// Pair it with `origiri_hyohon_lint::exported_components` to require a
/// specimen for every component a library exports. Skipped on filtered
/// runs, where most components are legitimately absent.
pub struct Coverage {
    required: Vec<String>,
    seen: Mutex<HashSet<String>>,
}

impl Coverage {
    pub fn new(required: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            required: required.into_iter().map(Into::into).collect(),
            seen: Mutex::new(HashSet::new()),
        }
    }
}

impl Observation for Coverage {
    fn rule(&self) -> &'static str {
        "coverage"
    }

    fn observe(&self, frame: &Frame<'_>, _findings: &mut Findings<'_>) {
        lock(&self.seen).extend(frame.elements.iter().map(|e| e.type_name.clone()));
    }

    fn finish(&mut self, suite: &Suite<'_>, findings: &mut Findings<'_>) {
        if suite.filtered {
            return;
        }
        let seen = lock(&self.seen);
        for name in &self.required {
            if !seen.contains(name) {
                findings.report(name.clone(), format!("no specimen renders `{name}`"));
            }
        }
    }
}
