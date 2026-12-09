use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use super::{Findings, Observation, Suite, lock};
use crate::element;
use crate::frame::{Frame, Pixels};
use crate::golden_file;

/// Environment variable that switches golden observations to update mode.
pub const UPDATE_ENV: &str = "HYOHON_UPDATE";

/// One kind of golden file in a directory: naming, update mode, and stale
/// detection. Edge-case frames are never goldens.
struct GoldenDir {
    dir: PathBuf,
    /// File suffix including the dot, e.g. `.png`.
    suffix: &'static str,
    update: bool,
    seen: Mutex<HashSet<String>>,
}

enum Slot {
    /// Update mode: write the golden here.
    Write(PathBuf),
    /// Compare against this existing golden.
    Compare(PathBuf),
    /// No golden yet (already reported).
    Missing,
    /// Not a golden frame.
    Skip,
}

impl GoldenDir {
    fn new(dir: PathBuf, suffix: &'static str) -> Self {
        Self {
            dir,
            suffix,
            update: std::env::var(UPDATE_ENV).as_deref() == Ok("1"),
            seen: Mutex::new(HashSet::new()),
        }
    }

    fn file_name(&self, key: &str) -> String {
        let safe: String = key
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || "@+._-=".contains(c) {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        format!("{safe}{}", self.suffix)
    }

    fn slot(&self, frame: &Frame<'_>, findings: &mut Findings<'_>) -> Slot {
        if frame.edge_case.is_some() {
            return Slot::Skip;
        }
        let name = self.file_name(&frame.key);
        let path = self.dir.join(&name);
        lock(&self.seen).insert(name);
        if self.update {
            if let Err(e) = fs::create_dir_all(&self.dir) {
                findings.report(frame.key.clone(), format!("cannot create golden dir: {e}"));
                return Slot::Skip;
            }
            Slot::Write(path)
        } else if path.exists() {
            Slot::Compare(path)
        } else {
            findings.report(
                frame.key.clone(),
                format!(
                    "missing golden {} (run with {UPDATE_ENV}=1)",
                    path.display()
                ),
            );
            Slot::Missing
        }
    }

    /// Reports (or, in update mode, deletes) goldens no frame produced.
    /// Never on a filtered run: the other goldens are not stale, just unseen.
    fn finish(&self, suite: &Suite<'_>, findings: &mut Findings<'_>) {
        if suite.filtered {
            return;
        }
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return;
        };
        let seen = lock(&self.seen);
        let mut stale: Vec<(String, PathBuf)> = entries
            .filter_map(Result::ok)
            .filter_map(|e| {
                let name = e.file_name().to_str()?.to_string();
                (name.ends_with(self.suffix) && !seen.contains(&name)).then(|| (name, e.path()))
            })
            .collect();
        stale.sort();
        for (name, path) in stale {
            if self.update {
                let _ = fs::remove_file(&path);
            } else {
                findings.report(
                    format!("stale/{name}"),
                    format!(
                        "golden {} matches no frame (run with {UPDATE_ENV}=1)",
                        path.display()
                    ),
                );
            }
        }
    }
}

/// Per-frame visual regression test against `<dir>/<frame key>.png`.
///
/// With `HYOHON_UPDATE=1` goldens are (re)written and stale ones deleted.
/// Otherwise a mismatch writes `<key>.actual.png` and `<key>.diff.png` to
/// the artifacts directory.
pub struct PixelGolden {
    goldens: GoldenDir,
    artifacts: PathBuf,
}

impl PixelGolden {
    pub fn new(dir: impl Into<PathBuf>, artifacts: impl Into<PathBuf>) -> Self {
        Self {
            goldens: GoldenDir::new(dir.into(), ".png"),
            artifacts: artifacts.into(),
        }
    }

    /// Overrides update mode (default: `HYOHON_UPDATE=1`).
    pub fn update(mut self, update: bool) -> Self {
        self.goldens.update = update;
        self
    }

    fn write_artifacts(&self, key: &str, actual: &Pixels, golden: &Pixels) -> String {
        if fs::create_dir_all(&self.artifacts).is_err() {
            return String::new();
        }
        let stem = self.goldens.file_name(key);
        let stem = stem.trim_end_matches(".png");
        let actual_path = self.artifacts.join(format!("{stem}.actual.png"));
        if actual.write_png(&actual_path).is_err() {
            return String::new();
        }
        let mut out = format!("; actual: {}", actual_path.display());
        if (actual.width, actual.height) == (golden.width, golden.height) {
            let diff_path = self.artifacts.join(format!("{stem}.diff.png"));
            if actual.diff_image(golden).write_png(&diff_path).is_ok() {
                out.push_str(&format!("; diff: {}", diff_path.display()));
            }
        }
        out
    }
}

impl Observation for PixelGolden {
    fn rule(&self) -> &'static str {
        "pixel-golden"
    }

    fn observe(&self, frame: &Frame<'_>, findings: &mut Findings<'_>) {
        let path = match self.goldens.slot(frame, findings) {
            Slot::Write(path) => {
                if let Err(e) = frame
                    .pixels
                    .encode_png()
                    .and_then(|png| golden_file::write(&path, &png))
                {
                    findings.report(frame.key.clone(), format!("cannot write golden: {e}"));
                }
                return;
            }
            Slot::Compare(path) => path,
            Slot::Missing | Slot::Skip => return,
        };
        let golden = match golden_file::read(&path).and_then(|png| Pixels::decode_png(&png)) {
            Ok(p) => p,
            Err(e) => {
                findings.report(frame.key.clone(), format!("cannot read golden: {e}"));
                return;
            }
        };
        let message = match frame.pixels.diff(&golden) {
            Some(d) if d.differing == 0 => return,
            Some(d) => format!(
                "{}/{} pixels differ (max channel delta {})",
                d.differing, d.total, d.max_channel_delta
            ),
            None => format!(
                "size changed: {}x{} (golden {}x{})",
                frame.pixels.width, frame.pixels.height, golden.width, golden.height
            ),
        };
        let artifacts = self.write_artifacts(&frame.key, &frame.pixels, &golden);
        findings.report(frame.key.clone(), format!("{message}{artifacts}"));
    }

    fn finish(&mut self, suite: &Suite<'_>, findings: &mut Findings<'_>) {
        self.goldens.finish(suite, findings);
    }
}

/// Tab presses recorded for the focus order of a primary frame.
const FOCUS_ORDER_MAX: usize = 32;

/// Per-frame layout regression test against `<dir>/<frame key>.layout.txt`:
/// the resolved element tree (labels, types, geometry, roles, focus) as
/// text, so a change reads as "`btn` grew from 50 to 52 px" rather than a
/// pixel count. Primary frames also record the Tab focus order.
pub struct GeometryGolden {
    goldens: GoldenDir,
}

impl GeometryGolden {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            goldens: GoldenDir::new(dir.into(), ".layout.txt"),
        }
    }

    /// Overrides update mode (default: `HYOHON_UPDATE=1`).
    pub fn update(mut self, update: bool) -> Self {
        self.goldens.update = update;
        self
    }
}

impl Observation for GeometryGolden {
    fn rule(&self) -> &'static str {
        "geometry-golden"
    }

    fn observe(&self, frame: &Frame<'_>, findings: &mut Findings<'_>) {
        let mut actual = element::to_text(&frame.elements);
        if frame.primary {
            match frame.stage().focus_order(FOCUS_ORDER_MAX) {
                Ok(order) if !order.is_empty() => {
                    actual.push_str(&format!("focus order: {}\n", order.join(" -> ")));
                }
                Ok(_) => {}
                Err(e) => findings.report(frame.key.clone(), e),
            }
        }
        let path = match self.goldens.slot(frame, findings) {
            Slot::Write(path) => {
                if let Err(e) = golden_file::write(&path, actual.as_bytes()) {
                    findings.report(frame.key.clone(), format!("cannot write golden: {e}"));
                }
                return;
            }
            Slot::Compare(path) => path,
            Slot::Missing | Slot::Skip => return,
        };
        let golden = match golden_file::read(&path)
            .and_then(|bytes| String::from_utf8(bytes).map_err(|e| e.to_string()))
        {
            Ok(text) => text,
            Err(e) => {
                findings.report(frame.key.clone(), format!("cannot read golden: {e}"));
                return;
            }
        };
        if golden != actual {
            findings.report(
                frame.key.clone(),
                format!("layout changed:\n{}", line_diff(&golden, &actual)),
            );
        }
    }

    fn finish(&mut self, suite: &Suite<'_>, findings: &mut Findings<'_>) {
        self.goldens.finish(suite, findings);
    }
}

/// Lines only in `old` (`-`) and only in `new` (`+`), in order.
fn line_diff(old: &str, new: &str) -> String {
    let old_lines: HashSet<&str> = old.lines().collect();
    let new_lines: HashSet<&str> = new.lines().collect();
    let mut out = String::new();
    for line in old.lines().filter(|l| !new_lines.contains(l)) {
        out.push_str(&format!("  - {line}\n"));
    }
    for line in new.lines().filter(|l| !old_lines.contains(l)) {
        out.push_str(&format!("  + {line}\n"));
    }
    out
}
