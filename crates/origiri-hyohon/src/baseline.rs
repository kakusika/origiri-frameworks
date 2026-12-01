//! Baseline (ratchet): accepted findings that do not fail the suite.
//!
//! One finding per line, `[rule] key`; `#` starts a comment. New findings
//! fail; baseline entries that no longer occur are reported as stale so the
//! file only ever shrinks.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use crate::observe::Finding;

/// Environment variable that rewrites the baseline from the current run.
pub const UPDATE_BASELINE_ENV: &str = "HYOHON_UPDATE_BASELINE";

pub(crate) struct Baseline {
    entries: BTreeSet<(String, String)>,
}

impl Baseline {
    pub fn load(path: &Path) -> Result<Self, String> {
        let mut entries = BTreeSet::new();
        if path.exists() {
            let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
            for (n, line) in text.lines().enumerate() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let parsed = line
                    .strip_prefix('[')
                    .and_then(|rest| rest.split_once("] "))
                    .map(|(rule, key)| (rule.to_string(), key.to_string()));
                match parsed {
                    Some(entry) => {
                        entries.insert(entry);
                    }
                    None => {
                        return Err(format!(
                            "{}:{}: expected `[rule] key`, got `{line}`",
                            path.display(),
                            n + 1
                        ));
                    }
                }
            }
        }
        Ok(Self { entries })
    }

    pub fn contains(&self, finding: &Finding) -> bool {
        self.entries
            .contains(&(finding.rule.clone(), finding.key.clone()))
    }

    /// Entries no finding matched.
    pub fn stale(&self, findings: &[Finding]) -> Vec<String> {
        let current: BTreeSet<_> = findings
            .iter()
            .map(|f| (f.rule.clone(), f.key.clone()))
            .collect();
        self.entries
            .iter()
            .filter(|e| !current.contains(*e))
            .map(|(rule, key)| format!("[{rule}] {key}"))
            .collect()
    }

    pub fn write(path: &Path, findings: &[Finding]) -> Result<(), String> {
        let entries: BTreeSet<_> = findings.iter().map(|f| (&f.rule, &f.key)).collect();
        let mut text = String::from(
            "# origiri-hyohon baseline: accepted findings, one `[rule] key` per line.\n\
             # Fix entries and delete them; regenerate with HYOHON_UPDATE_BASELINE=1.\n",
        );
        for (rule, key) in entries {
            text.push_str(&format!("[{rule}] {key}\n"));
        }
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
    }
}
