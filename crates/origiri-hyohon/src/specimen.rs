//! Specimen discovery: every `export component X inherits Window` in a
//! specimen file is a specimen; its root `in property`s are its args.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use slint_interpreter::{ComponentDefinition, DiagnosticLevel, ValueType};

/// One discovered specimen.
#[derive(Debug, Clone)]
pub struct Specimen {
    /// The exported component name, e.g. `ActionButtonSpecimen`.
    pub name: String,
    /// The specimen file, relative to the suite root.
    pub file: PathBuf,
    /// Root properties declared by the specimen itself (inherited ones are
    /// not listed; see `ComponentDefinition::properties`).
    pub args: Vec<Arg>,
}

/// A specimen plus its compiled definition (thread-bound: `!Send`).
pub(crate) struct LoadedSpecimen {
    pub info: Specimen,
    pub definition: ComponentDefinition,
}

/// One specimen argument.
#[derive(Debug, Clone)]
pub struct Arg {
    pub name: String,
    pub ty: ValueType,
}

/// A compiler diagnostic, deduplicated across specimen files.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DiagnosticRecord {
    /// Source file relative to the suite root (absolute if outside it),
    /// `None` for diagnostics without a location.
    pub file: Option<PathBuf>,
    pub line: usize,
    pub is_error: bool,
    pub message: String,
}

/// Every `.slint` file under `dirs` (relative to `root`), sorted.
pub(crate) fn discover_files(root: &Path, dirs: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for dir in dirs {
        let dir = root.join(dir);
        collect_slint_files(&dir, &mut files)
            .map_err(|e| format!("cannot read specimen directory {}: {e}", dir.display()))?;
    }
    files.sort();
    Ok(files)
}

/// Compiles one specimen file on the current thread.
pub(crate) fn compile_file(
    root: &Path,
    file: &Path,
    library_paths: &HashMap<String, PathBuf>,
) -> (Vec<LoadedSpecimen>, Vec<DiagnosticRecord>) {
    let mut compiler = slint_interpreter::Compiler::default();
    compiler.set_library_paths(library_paths.clone());
    let result = block_on(compiler.build_from_path(file));

    let diagnostics = result
        .diagnostics()
        .filter(|d| matches!(d.level(), DiagnosticLevel::Error | DiagnosticLevel::Warning))
        .map(|d| DiagnosticRecord {
            file: d.source_file().map(|p| relative_to(root, p)),
            line: d.line_column().0,
            is_error: d.level() == DiagnosticLevel::Error,
            message: d.message().to_string(),
        })
        .collect();

    let rel = relative_to(root, file);
    let mut specimens: Vec<LoadedSpecimen> = result
        .components()
        .map(|definition| {
            let args = definition
                .properties()
                .map(|(name, ty)| Arg { name, ty })
                .collect();
            LoadedSpecimen {
                info: Specimen {
                    name: definition.name().to_string(),
                    file: rel.clone(),
                    args,
                },
                definition,
            }
        })
        .collect();
    specimens.sort_by(|a, b| a.info.name.cmp(&b.info.name));
    (specimens, diagnostics)
}

fn collect_slint_files(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect_slint_files(&path, out)?;
        } else if path.extension().is_some_and(|e| e == "slint") {
            out.push(path);
        }
    }
    Ok(())
}

pub(crate) fn relative_to(root: &Path, path: &Path) -> PathBuf {
    let root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    path.strip_prefix(&root)
        .map(Path::to_path_buf)
        .unwrap_or(path)
}

/// Drives a future that never actually waits (the interpreter's file loading
/// is synchronous behind an async API).
fn block_on<F: std::future::Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(value) = future.as_mut().poll(&mut cx) {
            return value;
        }
    }
}
