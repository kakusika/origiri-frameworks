//! Rule fixtures: every `// expect: <rule>` line in `fixtures/lint/rules`
//! must be reported by exactly that rule, and nothing else may be.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use origiri_hyohon_lint::{Lint, LintReport, rules};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/lint")
}

/// `(path, line, rule)` for every `// expect: <rule>` comment under `dir`.
fn expected(dir: &str) -> BTreeSet<(PathBuf, usize, String)> {
    fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                collect(&path, out);
            } else {
                out.push(path);
            }
        }
    }
    let mut paths = Vec::new();
    collect(&fixtures().join(dir), &mut paths);
    let mut out = BTreeSet::new();
    for path in paths {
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

/// Every finding of `report` is marked `// expect:` under `dir`, and every
/// mark is found.
#[track_caller]
fn assert_reports_exactly_the_marked_lines(report: &LintReport, dir: &str) {
    let found: BTreeSet<_> = report
        .findings
        .iter()
        .map(|f| (f.path.clone(), f.line, f.rule.clone()))
        .collect();
    let expected = expected(dir);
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
    assert_reports_exactly_the_marked_lines(&report, "rules");
}

#[test]
fn layer_rules_report_exactly_the_marked_lines() {
    let report = Lint::new(fixtures())
        .sources(["layers"])
        .rule(
            rules::LayerImports::new("@lib", "layers/lib")
                .layer(["layers/lib/tokens.slint"])
                .layer(["layers/lib/paint", "layers/lib/behavior"])
                .layer(["layers/lib/assembly"])
                .layer(["layers/lib/widgets"])
                .layer(["layers/lib/templates", "layers/views"])
                .entries(["layers/lib/barrel.slint"]),
        )
        .rule(
            rules::ForbiddenElements::new(
                "behavior-draws-nothing",
                ["layers/lib/behavior"],
                ["Rectangle", "Text"],
            )
            .hint("behavior only turns input into state"),
        )
        .rule(rules::ForbiddenElements::new(
            "paint-takes-no-input",
            ["layers/lib/paint"],
            ["TouchArea", "FocusScope"],
        ))
        .rule(rules::ForbiddenBindings::new(
            "a11y-in-assembly",
            ["layers/lib/paint", "layers/lib/behavior"],
            ["accessible-"],
        ))
        .rule(
            rules::ForbiddenProperties::new("ground-colors", "Tokens", ["on-surface"])
                .hint("use `Tokens.on()`"),
        )
        .run();

    assert_eq!(report.files, 12);
    assert_reports_exactly_the_marked_lines(&report, "layers");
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
