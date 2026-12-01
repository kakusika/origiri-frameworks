use std::collections::HashMap;

use super::{Findings, Observation, Suite};

/// Reports every compiler warning and error seen while loading specimens
/// (including those in the widgets they import).
///
/// Keys are `<file>: <first message line>` without the line number, so
/// baselines survive unrelated edits; repeated messages in one file get a
/// ` (#n)` suffix.
#[derive(Default)]
pub struct Diagnostics;

impl Observation for Diagnostics {
    fn rule(&self) -> &'static str {
        "diagnostics"
    }

    fn finish(&mut self, suite: &Suite<'_>, findings: &mut Findings<'_>) {
        let mut records: Vec<_> = suite.diagnostics.iter().collect();
        records.sort_by(|a, b| (&a.file, a.line, &a.message).cmp(&(&b.file, b.line, &b.message)));

        let mut occurrences = HashMap::<String, usize>::new();
        for d in records {
            let file = d
                .file
                .as_ref()
                .map(|f| f.display().to_string())
                .unwrap_or_else(|| "<no file>".to_string());
            let headline = d.message.lines().next().unwrap_or_default();
            let base = format!("{file}: {headline}");
            let n = occurrences.entry(base.clone()).or_default();
            *n += 1;
            let key = if *n == 1 {
                base
            } else {
                format!("{base} (#{n})")
            };
            let level = if d.is_error { "error" } else { "warning" };
            findings.report(key, format!("{level} at {file}:{}: {}", d.line, d.message));
        }
    }
}
