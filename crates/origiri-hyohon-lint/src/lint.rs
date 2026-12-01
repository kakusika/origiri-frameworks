//! The lint runner: collect `.slint` files, run rules, apply
//! `// lint-allow: <reason>` suppressions.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::syntax::SourceFile;

/// A source-level check over every parsed file.
pub trait Rule {
    /// Rule name, shown in findings.
    fn name(&self) -> &str;

    /// Checks `file`. `files` is the whole set, for rules that need facts
    /// from other files (e.g. which components clip).
    fn check(&self, file: &SourceFile, files: &[SourceFile], findings: &mut Vec<Finding>);
}

/// One problem found by a rule.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub path: PathBuf,
    pub line: usize,
    pub rule: String,
    pub message: String,
}

impl Finding {
    pub fn new(
        rule: &dyn Rule,
        file: &SourceFile,
        line: usize,
        message: impl Into<String>,
    ) -> Self {
        Self {
            path: file.path.clone(),
            line,
            rule: rule.name().to_string(),
            message: message.into(),
        }
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}: [{}] {}",
            self.path.display(),
            self.line,
            self.rule,
            self.message
        )
    }
}

/// Lints every `.slint` file under the given directories.
///
/// ```no_run
/// use origiri_hyohon_lint::{Lint, rules};
///
/// Lint::new(".")
///     .sources(["ui"])
///     .rule(rules::FractionalPx)
///     .run()
///     .assert_clean();
/// ```
///
/// A `// lint-allow: <reason>` comment suppresses every finding on its
/// line; a comment without a reason is itself a finding.
pub struct Lint {
    root: PathBuf,
    sources: Vec<PathBuf>,
    rules: Vec<Box<dyn Rule>>,
}

impl Lint {
    /// `root` is what source directories and finding paths are relative to.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            sources: Vec::new(),
            rules: Vec::new(),
        }
    }

    /// Directories (relative to the root) scanned recursively.
    pub fn sources(mut self, dirs: impl IntoIterator<Item = impl AsRef<Path>>) -> Self {
        self.sources
            .extend(dirs.into_iter().map(|d| d.as_ref().to_path_buf()));
        self
    }

    pub fn rule(mut self, rule: impl Rule + 'static) -> Self {
        self.rules.push(Box::new(rule));
        self
    }

    pub fn run(self) -> LintReport {
        let mut findings = Vec::new();
        let mut paths = Vec::new();
        for dir in &self.sources {
            collect_slint_files(&self.root.join(dir), &mut paths, &mut findings);
        }
        paths.sort();

        let mut files = Vec::new();
        for path in paths {
            let shown = path.strip_prefix(&self.root).unwrap_or(&path).to_path_buf();
            let parsed = std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|source| crate::compiler::parse_source(&shown, source));
            match parsed {
                Ok(file) => files.push(file),
                Err(message) => findings.push(Finding {
                    path: shown,
                    line: 0,
                    rule: "syntax".to_string(),
                    message,
                }),
            }
        }

        for file in &files {
            let mut found = Vec::new();
            for rule in &self.rules {
                rule.check(file, &files, &mut found);
            }
            found.retain(|f| !file.allows.contains_key(&f.line));
            findings.extend(found);
            for (&line, reason) in &file.allows {
                if reason.is_empty() {
                    findings.push(Finding {
                        path: file.path.clone(),
                        line,
                        rule: "lint-allow".to_string(),
                        message: "`lint-allow:` needs a reason".to_string(),
                    });
                }
            }
        }

        findings.sort();
        findings.dedup();
        LintReport {
            files: files.len(),
            findings,
        }
    }
}

fn collect_slint_files(dir: &Path, out: &mut Vec<PathBuf>, findings: &mut Vec<Finding>) {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            findings.push(Finding {
                path: dir.to_path_buf(),
                line: 0,
                rule: "sources".to_string(),
                message: e.to_string(),
            });
            return;
        }
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_slint_files(&path, out, findings);
        } else if path.extension().is_some_and(|e| e == "slint") {
            out.push(path);
        }
    }
}

/// What a lint run found.
#[derive(Debug)]
pub struct LintReport {
    /// Number of files parsed.
    pub files: usize,
    /// Sorted by path, line, rule.
    pub findings: Vec<Finding>,
}

impl LintReport {
    /// Panics listing every finding, if any (or if no file was linted).
    #[track_caller]
    pub fn assert_clean(&self) {
        assert!(self.files > 0, "lint found no .slint files");
        if !self.findings.is_empty() {
            let list: Vec<String> = self.findings.iter().map(ToString::to_string).collect();
            panic!(
                "{} lint finding(s) (fix, or `// lint-allow: <reason>` on the line):\n{}",
                self.findings.len(),
                list.join("\n")
            );
        }
    }
}
