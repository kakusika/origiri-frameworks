//! Rule fixtures: every `// expect: <rule>` line in `fixtures/lint/rules`
//! must be reported by exactly that rule, and nothing else may be.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use origiri_hyohon_lint::{Lint, rules};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/lint")
}

/// `(path, line, rule)` for every `// expect: <rule>` comment.
fn expected(dir: &str) -> BTreeSet<(PathBuf, usize, String)> {
    let mut out = BTreeSet::new();
    let mut entries: Vec<_> = std::fs::read_dir(fixtures().join(dir))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        let source = std::fs::read_to_string(&path).unwrap();
        for (i, line) in source.lines().enumerate() {
            if let Some((_, rule)) = line.split_once("// expect: ") {
                let rel = path.strip_prefix(fixtures()).unwrap().to_path_buf();
                out.insert((rel, i + 1, rule.trim().to_string()));
            }
        }
    }
    out
}

#[test]
fn rules_report_exactly_the_marked_lines() {
    let report = Lint::new(fixtures())
        .sources(["rules"])
        .rule(
            rules::LengthLiterals::new(
                "spacing-tokens",
                [
                    "padding",
                    "padding-left",
                    "padding-right",
                    "padding-top",
                    "padding-bottom",
                    "spacing",
                ],
            )
            .hint("use spacing tokens"),
        )
        .rule(
            rules::LengthLiterals::new("border-width-tokens", ["border-width"]).declarations(false),
        )
        .rule(rules::FractionalPx)
        .rule(rules::RoundedCentering)
        .rule(rules::ParentSizeInPaddedLayout)
        .rule(
            rules::HorizontalLayoutCentering::default()
                .fixed_widgets_in(["BarStart"], ["DragHandle"]),
        )
        .rule(rules::ClippedTextElides)
        .rule(rules::CenteredTextHeight)
        .rule(rules::ForbiddenGlyphs::new(['×', '‹']))
        .run();

    assert_eq!(report.files, 3);
    let found: BTreeSet<_> = report
        .findings
        .iter()
        .map(|f| (f.path.clone(), f.line, f.rule.clone()))
        .collect();
    let expected = expected("rules");
    let missing: Vec<_> = expected.difference(&found).collect();
    let unexpected: Vec<_> = report
        .findings
        .iter()
        .filter(|f| !expected.contains(&(f.path.clone(), f.line, f.rule.clone())))
        .map(ToString::to_string)
        .collect();
    assert!(
        missing.is_empty() && unexpected.is_empty(),
        "missing: {missing:#?}\nunexpected:\n{}",
        unexpected.join("\n")
    );
}

#[test]
fn unparsable_files_are_findings() {
    let report = Lint::new(fixtures()).sources(["syntax"]).run();
    assert_eq!(report.files, 0);
    assert_eq!(report.findings.len(), 1, "{:#?}", report.findings);
    assert_eq!(report.findings[0].rule, "syntax");
    assert_eq!(report.findings[0].path, Path::new("syntax/broken.slint"));
}

#[test]
fn missing_source_dirs_are_findings() {
    let report = Lint::new(fixtures()).sources(["nope"]).run();
    assert_eq!(report.findings.len(), 1);
    assert_eq!(report.findings[0].rule, "sources");
}
