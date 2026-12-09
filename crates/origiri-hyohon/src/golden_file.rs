//! Reading and writing golden files the way Git stores them.
//!
//! A repository may keep goldens in Git LFS. Git's checkout turns a stored
//! LFS pointer into the file's content and `git add` turns content back into
//! a pointer, but tools that write the working copy themselves (Jujutsu, for
//! one) never run those filters: the working copy then holds pointers, and
//! a golden written there is committed as raw content. Goldens therefore go
//! through these two functions, which do the filters' work explicitly with
//! `git lfs smudge` / `git lfs clean`. Outside a Git work tree, or for paths
//! that are not LFS-tracked, they are plain file reads and writes.

use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

/// First line of every Git LFS pointer file.
const LFS_POINTER_HEADER: &[u8] = b"version https://git-lfs.github.com/spec/v1\n";

/// Reads a golden's content, resolving a Git LFS pointer to the file it
/// stands for.
pub fn read(path: &Path) -> Result<Vec<u8>, String> {
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !bytes.starts_with(LFS_POINTER_HEADER) {
        return Ok(bytes);
    }
    git_lfs(path, "smudge", &bytes)
        .map_err(|e| format!("{}: cannot resolve Git LFS pointer: {e}", path.display()))
}

/// Writes a golden. When the path is LFS-tracked, its content goes to the
/// LFS store and the working copy gets the pointer, as `git add` would.
pub fn write(path: &Path, content: &[u8]) -> Result<(), String> {
    let stored = if lfs_tracked(path) {
        git_lfs(path, "clean", content)
            .map_err(|e| format!("{}: cannot store in Git LFS: {e}", path.display()))?
    } else {
        content.to_vec()
    };
    fs::write(path, stored).map_err(|e| format!("{}: {e}", path.display()))
}

/// Whether `.gitattributes` routes `path` through the LFS filter. `false`
/// outside a Git work tree.
fn lfs_tracked(path: &Path) -> bool {
    let Some((dir, name)) = split(path) else {
        return false;
    };
    let Ok(output) = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["check-attr", "filter", "--"])
        .arg(name)
        .output()
    else {
        return false;
    };
    output.status.success()
        && String::from_utf8_lossy(&output.stdout)
            .trim_end()
            .ends_with(": filter: lfs")
}

/// Pipes `input` through `git lfs <filter> -- <path>` and returns its output.
fn git_lfs(path: &Path, filter: &str, input: &[u8]) -> Result<Vec<u8>, String> {
    let (dir, name) = split(path).ok_or("path has no file name")?;
    let mut child = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["lfs", filter, "--"])
        .arg(name)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run git: {e}"))?;
    // Feed stdin from a thread: a large input could otherwise fill the
    // stdout pipe before git has read all of it, deadlocking both sides.
    let mut stdin = child.stdin.take().ok_or("git stdin unavailable")?;
    let input = input.to_vec();
    let feeder = std::thread::spawn(move || stdin.write_all(&input));
    let output = child
        .wait_with_output()
        .map_err(|e| format!("git lfs {filter}: {e}"))?;
    feeder
        .join()
        .map_err(|_| format!("git lfs {filter}: stdin writer panicked"))?
        .map_err(|e| format!("git lfs {filter}: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "git lfs {filter} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(output.stdout)
}

/// `path` as (directory to run git in, file name relative to it).
fn split(path: &Path) -> Option<(&Path, &std::ffi::OsStr)> {
    let name = path.file_name()?;
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    Some((dir, name))
}
