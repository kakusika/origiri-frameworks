//! `origiri-hyohon` (標本, "specimen"): a Storybook-style runner for Slint.
//!
//! Every observation runs over every specimen under every combination of
//! conditions:
//!
//! - **Specimen**: an `export component X inherits Window` in a specimen
//!   file. Its root `in property`s are its args; variants are plain Slint
//!   inheritance (`export component XPrimary inherits X { primary: true; }`).
//!   Specimens are loaded at runtime with `slint-interpreter`, so adding one
//!   needs no Rust code.
//! - **Condition**: a theme, size, scale factor, or interaction state,
//!   combined into a [`Matrix`].
//! - **Observation**: a check over each captured [`Frame`] (pixels plus the
//!   resolved element tree) and over the whole [`Suite`].
//! - **Baseline**: accepted findings; new ones fail, fixed ones must be
//!   removed (a ratchet).
//!
//! The crate is toolkit-generic: project rules and conditions (themes,
//! token checks) plug in from the consuming test.
//!
//! # Frames
//!
//! Each specimen is captured under every matrix combination, plus:
//! - **edge cases** ([`EdgeCases`]): one arg at a time pushed to extreme
//!   values, in the slot sized for the defaults; invariant checks only;
//! - **probes** (e.g. [`Interaction`]): one condition at a time on top of
//!   the first combination; golden-snapshotted.
//!
//! Specimen files run in parallel (`HYOHON_THREADS`, default: the number of
//! CPUs), each on a fresh thread; frames of one file run in order on its
//! thread. Observations are therefore shared across threads (`Sync`).
//!
//! The first combination with nothing on top is the *primary* frame:
//! combination-independent checks (accessibility, hit targets, focus order)
//! read it alone.
//!
//! # Writing specimens
//!
//! - One file per widget; every `export component ... inherits Window` is a
//!   specimen. Name the base `<Widget>Specimen` and variants `<Widget><What>`.
//! - Give the window no fixed size: it opens at its preferred size. Set
//!   `preferred-width` for widgets that stretch.
//! - Expose what varies as root `in property`s (edge cases come from them).
//!   Avoid names `Window` already has, such as `title`: the specimen then
//!   fails to compile.
//! - Export the globals conditions write to (`export { Tokens }`).
//! - Pin anything time-based (e.g. auto-hide timers) far beyond the settle
//!   time, or frames will not be deterministic.

mod baseline;
mod condition;
mod edge;
mod element;
mod frame;
pub mod golden_file;
mod interaction;
mod internals;
pub mod observe;
mod platform;
mod report;
mod specimen;
mod stage;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use slint::ComponentHandle;

pub use baseline::UPDATE_BASELINE_ENV;
pub use condition::{Condition, Matrix, Only, Scale, Size};
pub use edge::{EdgeCaseInfo, EdgeCases};
pub use element::{
    ElementSnapshot, FOCUSABLE_TYPES, POINTER_TYPES, TouchState, to_text as elements_to_text,
};
pub use frame::{Frame, PixelDiff, Pixels};
pub use interaction::{Interaction, Keys};
pub use observe::UPDATE_GOLDEN_ENV;
pub use observe::{Finding, Findings, Observation, Suite};
pub use report::Report;
pub use slint_interpreter::{Value, ValueType};
use specimen::LoadedSpecimen;
pub use specimen::{Arg, DiagnosticRecord, Specimen};
pub use stage::Stage;

/// Environment variable restricting a run to specimens whose name contains
/// its value (like opening a single story).
pub const FILTER_ENV: &str = "HYOHON_FILTER";

/// Environment variable setting how many specimen files run at once
/// (default: the number of CPUs).
pub const THREADS_ENV: &str = "HYOHON_THREADS";

type ParityCapture = Box<dyn Fn() -> Result<(Pixels, Vec<ElementSnapshot>), String> + Send + Sync>;

/// A specimen suite: where specimens live, what to observe, and under which
/// conditions.
pub struct Hyohon {
    root: PathBuf,
    library_paths: HashMap<String, PathBuf>,
    specimen_dirs: Vec<PathBuf>,
    matrix: Matrix,
    observations: Vec<Box<dyn Observation>>,
    baseline: Option<PathBuf>,
    parity: Vec<(String, ParityCapture)>,
    edge_cases: Option<EdgeCases>,
    probes: Vec<Arc<dyn Condition>>,
    filter: Option<String>,
    threads: Option<usize>,
}

impl Hyohon {
    /// A suite rooted at `root`; every relative path given to the builder
    /// (and every path in findings) is relative to it.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            library_paths: HashMap::new(),
            specimen_dirs: Vec::new(),
            matrix: Matrix::new(),
            observations: Vec::new(),
            baseline: None,
            parity: Vec::new(),
            edge_cases: None,
            probes: Vec::new(),
            filter: None,
            threads: None,
        }
    }

    /// Slint library paths (`@name` imports) used to compile specimens.
    pub fn library_paths(mut self, paths: HashMap<String, PathBuf>) -> Self {
        self.library_paths.extend(paths);
        self
    }

    /// A directory searched recursively for specimen files.
    pub fn specimens(mut self, dir: impl AsRef<Path>) -> Self {
        self.specimen_dirs.push(dir.as_ref().to_path_buf());
        self
    }

    pub fn conditions(mut self, matrix: Matrix) -> Self {
        self.matrix = matrix;
        self
    }

    /// Adds probes: each condition runs alone on top of the first matrix
    /// combination (e.g. interaction states), and is golden-snapshotted.
    /// Probes that do not apply to a specimen are skipped.
    pub fn probes<C: Condition + 'static>(mut self, probes: impl IntoIterator<Item = C>) -> Self {
        self.probes.extend(
            probes
                .into_iter()
                .map(|c| Arc::new(c) as Arc<dyn Condition>),
        );
        self
    }

    /// Restricts the run to specimens whose name contains `filter` (like
    /// opening a single story). Defaults to `HYOHON_FILTER`.
    pub fn filter(mut self, filter: impl Into<String>) -> Self {
        self.filter = Some(filter.into());
        self
    }

    /// How many specimen files run at once (each on a fresh thread).
    /// Defaults to `HYOHON_THREADS`, else the number of CPUs.
    pub fn threads(mut self, threads: usize) -> Self {
        self.threads = Some(threads.max(1));
        self
    }

    /// Adds edge-case frames: each arg of each specimen pushed to the values
    /// in `edge_cases`, one arg at a time, under the first condition
    /// combination only (args x matrix would explode).
    pub fn edge_cases(mut self, edge_cases: EdgeCases) -> Self {
        self.edge_cases = Some(edge_cases);
        self
    }

    pub fn observe(mut self, observation: impl Observation + 'static) -> Self {
        self.observations.push(Box::new(observation));
        self
    }

    pub fn observe_all(
        mut self,
        observations: impl IntoIterator<Item = Box<dyn Observation>>,
    ) -> Self {
        self.observations.extend(observations);
        self
    }

    /// Per-frame goldens in `dir`: pixels (`<key>.png`) and the resolved
    /// element tree (`<key>.layout.txt`). Pixel mismatch artifacts go to
    /// `artifacts`. Edge-case frames are not snapshotted.
    pub fn golden(self, dir: impl AsRef<Path>, artifacts: impl AsRef<Path>) -> Self {
        let dir = self.root.join(dir);
        let pixels = observe::PixelGolden::new(&dir, self.root.join(artifacts));
        self.observe(pixels)
            .observe(observe::GeometryGolden::new(dir))
    }

    /// Baseline file of accepted findings.
    pub fn baseline(mut self, path: impl AsRef<Path>) -> Self {
        self.baseline = Some(self.root.join(path));
        self
    }

    /// Checks that the interpreter renders `specimen` exactly like its
    /// compiled counterpart (pixels and element tree, default conditions).
    ///
    /// `create` runs on the worker thread of the specimen's file, so it must
    /// be `Send + Sync` (a generated `Specimen::new` is).
    pub fn parity<T: ComponentHandle + 'static>(
        mut self,
        specimen: &str,
        create: impl Fn() -> Result<T, slint::PlatformError> + Send + Sync + 'static,
    ) -> Self {
        let capture: ParityCapture = Box::new(move || {
            let component =
                create().map_err(|e| format!("cannot create compiled specimen: {e}"))?;
            let _ = component.window();
            let window = platform::take_created_window()
                .ok_or("compiled specimen did not create a hyohon window")?;
            stage::present(&window, 1.0, None, None, || component.show())?;
            let pixels = stage::render_settled(&window);
            let elements = element::snapshot(&component);
            let _ = component.hide();
            Ok((pixels, elements))
        });
        self.parity.push((specimen.to_string(), capture));
        self
    }

    /// Runs the suite.
    ///
    /// Each specimen file runs on a fresh worker thread (one at a time):
    /// Slint's state is thread-local, and a panic can leave it inconsistent,
    /// so isolating files keeps one broken widget from poisoning the rest.
    pub fn run(mut self) -> Report {
        let mut report = Report {
            baseline_path: self.baseline.clone(),
            ..Report::default()
        };
        let files = match specimen::discover_files(&self.root, &self.specimen_dirs) {
            Ok(files) => files,
            Err(e) => {
                report.errors.push(e);
                return report;
            }
        };
        let filter = self
            .filter
            .clone()
            .or_else(|| std::env::var(FILTER_ENV).ok())
            .filter(|f| !f.is_empty());
        let combinations = self.matrix.combinations();

        let mut findings = Vec::new();
        let mut specimens = Vec::<Specimen>::new();
        let mut diagnostics = Vec::<DiagnosticRecord>::new();
        let mut frame_keys = Vec::new();
        let mut parity_seen = Vec::<String>::new();

        let threads = self
            .threads
            .or_else(|| std::env::var(THREADS_ENV).ok()?.parse().ok())
            .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get()))
            .clamp(1, files.len().max(1));
        let outcomes = self.run_files(&files, filter.as_deref(), &combinations, threads);

        for (file, outcome) in files.iter().zip(outcomes) {
            match outcome {
                Ok(out) => {
                    for s in &out.specimens {
                        if let Some(other) = specimens.iter().find(|o| o.name == s.name) {
                            report.errors.push(format!(
                                "specimen `{}` is defined in both {} and {}",
                                s.name,
                                other.file.display(),
                                s.file.display()
                            ));
                        }
                    }
                    specimens.extend(out.specimens);
                    for d in out.diagnostics {
                        if !diagnostics.contains(&d) {
                            diagnostics.push(d);
                        }
                    }
                    frame_keys.extend(out.frame_keys);
                    findings.extend(out.findings);
                    report.errors.extend(out.errors);
                    report.frames += out.frames;
                    parity_seen.extend(out.parity_seen);
                }
                Err(e) => report
                    .errors
                    .push(format!("{}: worker failed: {e}", file.display())),
            }
        }

        for (name, _) in &self.parity {
            let filtered_out = filter.as_deref().is_some_and(|f| !name.contains(f));
            if !filtered_out && !parity_seen.contains(name) {
                report
                    .errors
                    .push(format!("parity: no specimen named `{name}`"));
            }
        }

        report.specimens = specimens.len();
        let suite = Suite {
            root: &self.root,
            specimens: &specimens,
            diagnostics: &diagnostics,
            frame_keys: &frame_keys,
            filtered: filter.is_some(),
        };
        for observation in &mut self.observations {
            let mut sink = observe::Findings::new(observation.rule(), &mut findings);
            observation.finish(&suite, &mut sink);
        }

        findings.sort();
        findings.dedup();
        apply_baseline(
            &mut report,
            findings,
            self.baseline.as_deref(),
            filter.is_some(),
        );
        report
    }
}

impl Hyohon {
    /// Runs every file, `threads` at a time, each on a fresh thread (a
    /// panic leaves Slint's thread state untrusted, so no thread is reused).
    /// Outcomes come back in file order, so reports do not depend on timing.
    fn run_files(
        &self,
        files: &[PathBuf],
        filter: Option<&str>,
        combinations: &[Vec<Arc<dyn Condition>>],
        threads: usize,
    ) -> Vec<Result<FileOutcome, String>> {
        use std::sync::Mutex;
        use std::sync::atomic::{AtomicUsize, Ordering};

        let next = AtomicUsize::new(0);
        let slots: Vec<Mutex<Option<Result<FileOutcome, String>>>> =
            files.iter().map(|_| Mutex::new(None)).collect();
        std::thread::scope(|scope| {
            for _ in 0..threads {
                scope.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(file) = files.get(i) else {
                            break;
                        };
                        let job = FileJob {
                            root: &self.root,
                            file,
                            library_paths: &self.library_paths,
                            filter,
                            combinations,
                            observations: &self.observations,
                            parity: &self.parity,
                            edge_cases: self.edge_cases.as_ref(),
                            probes: &self.probes,
                        };
                        let outcome = std::thread::scope(|inner| {
                            std::thread::Builder::new()
                                .name(format!("hyohon {}", file.display()))
                                .spawn_scoped(inner, move || job.run())
                                .map_err(|e| e.to_string())?
                                .join()
                                .map_err(|p| panic_message(&*p))
                        });
                        *observe::lock(&slots[i]) = Some(outcome);
                    }
                });
            }
        });
        slots
            .into_iter()
            .map(|slot| {
                slot.into_inner()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .unwrap_or_else(|| Err("not run".to_string()))
            })
            .collect()
    }
}

/// Everything one specimen file's worker thread needs.
struct FileJob<'a> {
    root: &'a Path,
    file: &'a Path,
    library_paths: &'a HashMap<String, PathBuf>,
    filter: Option<&'a str>,
    combinations: &'a [Vec<Arc<dyn Condition>>],
    observations: &'a [Box<dyn Observation>],
    parity: &'a [(String, ParityCapture)],
    edge_cases: Option<&'a EdgeCases>,
    probes: &'a [Arc<dyn Condition>],
}

#[derive(Default)]
struct FileOutcome {
    specimens: Vec<Specimen>,
    diagnostics: Vec<DiagnosticRecord>,
    frame_keys: Vec<String>,
    findings: Vec<Finding>,
    errors: Vec<String>,
    frames: usize,
    parity_seen: Vec<String>,
}

impl FileJob<'_> {
    fn run(self) -> FileOutcome {
        let mut out = FileOutcome::default();
        if let Err(e) = platform::install() {
            out.errors.push(e);
            return out;
        }
        let (loaded, diagnostics) =
            specimen::compile_file(self.root, self.file, self.library_paths);
        out.diagnostics = diagnostics;
        let selected: Vec<&LoadedSpecimen> = loaded
            .iter()
            .filter(|s| self.filter.is_none_or(|f| s.info.name.contains(f)))
            .collect();
        out.specimens = selected.iter().map(|s| s.info.clone()).collect();

        // Set once a frame panics: Slint's thread state is no longer trusted.
        let mut poisoned_by: Option<String> = None;

        for &specimen in &selected {
            eprintln!("hyohon: {}", specimen.info.name);
            let edge_cases = match self.edge_cases {
                Some(cases) if poisoned_by.is_none() => {
                    match catch_panic(|| {
                        cases.for_specimen(
                            &specimen.info.name,
                            &specimen.definition,
                            &specimen.info.args,
                        )
                    }) {
                        Ok(Ok(cases)) => cases,
                        Ok(Err(e)) => {
                            out.errors.push(format!("{}: {e}", specimen.info.name));
                            Vec::new()
                        }
                        Err(panic) => {
                            let key = format!("{}/edge-cases", specimen.info.name);
                            observe::Findings::new("panic", &mut out.findings)
                                .report(key.clone(), format!("panicked: {panic}"));
                            poisoned_by = Some(key);
                            Vec::new()
                        }
                    }
                }
                _ => Vec::new(),
            };
            let first = self.combinations.first().map_or(&[][..], |c| c.as_slice());
            let shots = self
                .combinations
                .iter()
                .enumerate()
                .map(|(i, c)| Shot {
                    combination: c.as_slice(),
                    extra: Extra::None,
                    primary: i == 0,
                })
                .chain(edge_cases.iter().map(|e| Shot {
                    combination: first,
                    extra: Extra::Edge(e),
                    primary: false,
                }))
                .chain(
                    self.probes
                        .iter()
                        .filter(|p| p.selects(&specimen.info.name))
                        .map(|p| Shot {
                            combination: first,
                            extra: Extra::Probe(p),
                            primary: false,
                        }),
                );
            for shot in shots {
                let base_labels: Vec<String> = shot
                    .combination
                    .iter()
                    .map(|c| c.label())
                    .filter(|l| !l.is_empty())
                    .collect();
                let base_key = frame::frame_key(&specimen.info.name, &base_labels);
                let mut labels = base_labels;
                match &shot.extra {
                    Extra::None => {}
                    Extra::Edge(edge) => labels.push(edge.info.key_segment()),
                    Extra::Probe(probe) => labels.push(probe.label()),
                }
                let key = frame::frame_key(&specimen.info.name, &labels);
                if let Some(culprit) = &poisoned_by {
                    observe::Findings::new("panic", &mut out.findings).report(
                        key,
                        format!("skipped: {culprit} panicked earlier in this file"),
                    );
                    continue;
                }
                let observations = self.observations;
                let findings = &mut out.findings;
                let outcome = catch_panic(|| -> Result<bool, String> {
                    let Some(stage) = capture_frame(&specimen.definition, &shot)? else {
                        return Ok(false);
                    };
                    let frame = Frame {
                        specimen: &specimen.info,
                        conditions: labels,
                        edge_case: match &shot.extra {
                            Extra::Edge(e) => Some(e.info.clone()),
                            _ => None,
                        },
                        probe: match &shot.extra {
                            Extra::Probe(p) => Some(p.label()),
                            _ => None,
                        },
                        primary: shot.primary,
                        key: key.clone(),
                        base_key,
                        size: stage.size(),
                        scale: stage.scale_factor(),
                        pixels: stage.render(),
                        elements: stage.elements(),
                        stage: &stage,
                    };
                    for observation in observations {
                        let mut sink = observe::Findings::new(observation.rule(), findings);
                        observation.observe(&frame, &mut sink);
                    }
                    drop(frame);
                    stage.hide();
                    Ok(true)
                });
                match outcome {
                    Ok(Ok(true)) => {
                        out.frame_keys.push(key);
                        out.frames += 1;
                    }
                    Ok(Ok(false)) => {}
                    Ok(Err(e)) => out.errors.push(format!("{key}: {e}")),
                    Err(panic) => {
                        observe::Findings::new("panic", &mut out.findings)
                            .report(key.clone(), format!("panicked: {panic}"));
                        poisoned_by = Some(key);
                    }
                }
            }
        }

        for (name, capture) in self.parity {
            let Some(specimen) = selected.iter().find(|s| &s.info.name == name) else {
                continue;
            };
            out.parity_seen.push(name.clone());
            let key = format!("parity/{name}");
            if let Some(culprit) = &poisoned_by {
                observe::Findings::new("panic", &mut out.findings).report(
                    key,
                    format!("skipped: {culprit} panicked earlier in this file"),
                );
                continue;
            }
            let (findings, errors) = (&mut out.findings, &mut out.errors);
            let outcome = catch_panic(|| check_parity(name, capture, specimen, findings, errors));
            if let Err(panic) = outcome {
                observe::Findings::new("panic", &mut out.findings)
                    .report(key.clone(), format!("panicked: {panic}"));
                poisoned_by = Some(key);
            }
        }
        out
    }
}

/// Runs `f`, turning a panic into its message.
fn catch_panic<R>(f: impl FnOnce() -> R) -> Result<R, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).map_err(|p| panic_message(&*p))
}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "non-string panic payload".to_string())
}

/// One frame to capture: a matrix combination, optionally plus an edge case
/// or a probe on top of it.
struct Shot<'s> {
    combination: &'s [Arc<dyn Condition>],
    extra: Extra<'s>,
    /// The first matrix combination with nothing on top.
    primary: bool,
}

enum Extra<'s> {
    None,
    Edge(&'s edge::EdgeCase),
    Probe(&'s Arc<dyn Condition>),
}

/// Instantiates, conditions, and shows a specimen for `shot`. `None` when a
/// probe does not apply to this specimen.
fn capture_frame(
    definition: &slint_interpreter::ComponentDefinition,
    shot: &Shot<'_>,
) -> Result<Option<Stage>, String> {
    let instance = definition
        .create()
        .map_err(|e| format!("cannot instantiate: {e}"))?;
    let mut stage = Stage::new(instance)?;
    let probe = match &shot.extra {
        Extra::Probe(p) => Some(*p),
        _ => None,
    };
    let conditions = || shot.combination.iter().chain(probe);
    for condition in conditions() {
        condition.prepare(&mut stage)?;
    }
    stage.show()?;
    // The window keeps the width measured with the default args: the edge
    // value lands in a fixed-width slot, as it would in a real layout; the
    // height follows the content (see `Stage::grow_height_to_content`).
    if let Extra::Edge(edge) = &shot.extra {
        stage.set_arg(&edge.info.arg, edge.value.clone())?;
        stage.render();
        stage.grow_height_to_content();
    }
    if probe.is_some_and(|p| !p.applies(&stage)) {
        stage.hide();
        return Ok(None);
    }
    for condition in conditions() {
        condition.act(&stage)?;
    }
    Ok(Some(stage))
}

fn check_parity(
    name: &str,
    capture: &ParityCapture,
    specimen: &LoadedSpecimen,
    findings: &mut Vec<Finding>,
    errors: &mut Vec<String>,
) {
    let shot = Shot {
        combination: &[],
        extra: Extra::None,
        primary: true,
    };
    let interpreted = match capture_frame(&specimen.definition, &shot) {
        Ok(Some(stage)) => {
            let out = (stage.render(), stage.elements());
            stage.hide();
            out
        }
        Ok(None) => unreachable!("plain shots always apply"),
        Err(e) => {
            errors.push(format!("parity {name}: {e}"));
            return;
        }
    };
    let compiled = match capture() {
        Ok(out) => out,
        Err(e) => {
            errors.push(format!("parity {name}: {e}"));
            return;
        }
    };
    let mut sink = observe::Findings::new("parity", findings);
    match interpreted.0.diff(&compiled.0) {
        Some(d) if d.differing == 0 => {}
        Some(d) => sink.report(
            format!("{name}/pixels"),
            format!(
                "interpreter vs compiled: {}/{} pixels differ",
                d.differing, d.total
            ),
        ),
        None => sink.report(
            format!("{name}/pixels"),
            format!(
                "interpreter renders {}x{}, compiled {}x{}",
                interpreted.0.width, interpreted.0.height, compiled.0.width, compiled.0.height
            ),
        ),
    }
    if interpreted.1 != compiled.1 {
        sink.report(
            format!("{name}/elements"),
            format!(
                "interpreter vs compiled element trees differ:\n--- interpreter\n{}--- compiled\n{}",
                element::to_text(&interpreted.1),
                element::to_text(&compiled.1)
            ),
        );
    }
}

fn apply_baseline(
    report: &mut Report,
    findings: Vec<Finding>,
    path: Option<&Path>,
    filtered: bool,
) {
    let Some(path) = path else {
        report.findings = findings;
        return;
    };
    if std::env::var(UPDATE_BASELINE_ENV).as_deref() == Ok("1") {
        if filtered {
            report.errors.push(format!(
                "refusing {UPDATE_BASELINE_ENV}=1 on a {FILTER_ENV} run: it would drop every \
                 entry outside the filter"
            ));
            report.findings = findings;
            return;
        }
        if let Err(e) = baseline::Baseline::write(path, &findings) {
            report.errors.push(format!("cannot write baseline: {e}"));
        }
        report.baselined = findings;
        return;
    }
    let baseline = match baseline::Baseline::load(path) {
        Ok(b) => b,
        Err(e) => {
            report.errors.push(e);
            report.findings = findings;
            return;
        }
    };
    if !filtered {
        report.stale_baseline = baseline.stale(&findings);
    }
    let (accepted, new): (Vec<_>, Vec<_>) =
        findings.into_iter().partition(|f| baseline.contains(f));
    report.baselined = accepted;
    report.findings = new;
}
