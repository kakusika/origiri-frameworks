use std::fmt::Write as _;
use std::path::PathBuf;

use crate::baseline::UPDATE_BASELINE_ENV;
use crate::observe::Finding;

/// The outcome of a run.
#[derive(Debug, Default)]
pub struct Report {
    pub specimens: usize,
    pub frames: usize,
    /// Findings not covered by the baseline: these fail the run.
    pub findings: Vec<Finding>,
    /// Findings the baseline accepted.
    pub baselined: Vec<Finding>,
    /// Baseline entries that no longer occur (warn; delete them).
    pub stale_baseline: Vec<String>,
    /// Problems that stopped part of the run (compile errors, failing
    /// conditions). Never baselined.
    pub errors: Vec<String>,
    pub(crate) baseline_path: Option<PathBuf>,
}

impl Report {
    pub fn is_clean(&self) -> bool {
        self.findings.is_empty() && self.errors.is_empty()
    }

    /// Prints a summary and panics if the run is not clean.
    pub fn assert_clean(&self) {
        eprintln!("{}", self.summary());
        if !self.is_clean() {
            panic!("{}", self.failure_text());
        }
    }

    fn summary(&self) -> String {
        let mut s = format!(
            "hyohon: {} specimens, {} frames, {} new findings, {} baselined",
            self.specimens,
            self.frames,
            self.findings.len(),
            self.baselined.len()
        );
        if !self.stale_baseline.is_empty() {
            let _ = write!(
                s,
                "\nhyohon: {} stale baseline entries (fixed -- delete them):",
                self.stale_baseline.len()
            );
            for entry in &self.stale_baseline {
                let _ = write!(s, "\n  {entry}");
            }
        }
        s
    }

    fn failure_text(&self) -> String {
        let mut s = String::new();
        for e in &self.errors {
            let _ = writeln!(s, "error: {e}");
        }
        for f in &self.findings {
            let _ = writeln!(s, "[{}] {}\n    {}", f.rule, f.key, f.message);
        }
        if !self.findings.is_empty() {
            let _ = write!(
                s,
                "\nFix the findings above, or accept them with {UPDATE_BASELINE_ENV}=1"
            );
            if let Some(path) = &self.baseline_path {
                let _ = write!(s, " (writes {})", path.display());
            }
            s.push('.');
        }
        s
    }
}
