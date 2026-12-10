//! Reading and writing golden files the way Git stores them.
//!
//! A repository may keep goldens in Git LFS. Git's checkout turns a stored
//! LFS pointer into the file's content and `git add` turns content back into
//! a pointer, but tools that write the working copy themselves (Jujutsu, for
//! one) never run those filters: the working copy then holds pointers, and
//! a golden written there is committed as raw content. Goldens therefore go
//! through these two functions, which do the filters' work explicitly.
//!
//! A suite reads every golden on every run, so the filters' work is done in
//! process against the repository's local LFS store instead of spawning
//! `git lfs` per file (each spawn costs a substantial fraction of a second,
//! and a suite reads well over a thousand goldens). Git LFS itself still
//! decides where that store is: `git lfs env` is asked once per directory.
//! Only an object missing from the local store goes through
//! `git lfs smudge`, which can fetch it.
//!
//! Outside a Git work tree, or for paths that are not LFS-tracked, both are
//! plain file reads and writes.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use sha2::{Digest, Sha256};

/// First line of every Git LFS pointer file.
const LFS_POINTER_HEADER: &[u8] = b"version https://git-lfs.github.com/spec/v1\n";

/// Reads a golden's content, resolving a Git LFS pointer to the file it
/// stands for.
pub fn read(path: &Path) -> Result<Vec<u8>, String> {
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !bytes.starts_with(LFS_POINTER_HEADER) {
        return Ok(bytes);
    }
    let local = Pointer::parse(&bytes)
        .zip(store_for(path))
        .and_then(|(pointer, store)| store.read(&pointer));
    match local {
        Some(content) => Ok(content),
        None => smudge(path, &bytes)
            .map_err(|e| format!("{}: cannot resolve Git LFS pointer: {e}", path.display())),
    }
}

/// Writes a golden. When the path is LFS-tracked, its content goes to the
/// LFS store and the working copy gets the pointer, as `git add` would.
pub fn write(path: &Path, content: &[u8]) -> Result<(), String> {
    let stored = if lfs_tracked(path) {
        let store = store_for(path).ok_or_else(|| {
            format!(
                "{}: LFS-tracked, but no Git LFS store found (is git-lfs installed?)",
                path.display()
            )
        })?;
        let pointer = Pointer::of(content);
        store
            .write(&pointer, content)
            .map_err(|e| format!("{}: cannot store in Git LFS: {e}", path.display()))?;
        pointer.encode()
    } else {
        content.to_vec()
    };
    fs::write(path, stored).map_err(|e| format!("{}: {e}", path.display()))
}

/// A Git LFS pointer (spec v1) without extensions: the SHA-256 of the
/// content, as lowercase hex, and its size.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Pointer {
    oid: String,
    size: u64,
}

impl Pointer {
    /// The pointer `git lfs clean` makes for `content`.
    fn of(content: &[u8]) -> Self {
        Self {
            oid: sha256_hex(content),
            size: content.len() as u64,
        }
    }

    /// Parses a pointer file. `None` for anything this module cannot
    /// resolve itself (malformed, other hash algorithms, extensions): those
    /// are left to `git lfs smudge`.
    fn parse(bytes: &[u8]) -> Option<Self> {
        let text = std::str::from_utf8(bytes.strip_prefix(LFS_POINTER_HEADER)?).ok()?;
        let mut oid = None;
        let mut size = None;
        for line in text.lines() {
            let (key, value) = line.split_once(' ')?;
            match key {
                "oid" => oid = Some(value.strip_prefix("sha256:")?.to_string()),
                "size" => size = Some(value.parse().ok()?),
                _ => return None,
            }
        }
        let oid = oid.filter(|o| {
            o.len() == 64 && o.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        })?;
        Some(Self { oid, size: size? })
    }

    /// The pointer file's bytes, exactly as `git lfs clean` writes them.
    fn encode(&self) -> Vec<u8> {
        let mut out = LFS_POINTER_HEADER.to_vec();
        out.extend_from_slice(format!("oid sha256:{}\nsize {}\n", self.oid, self.size).as_bytes());
        out
    }

    /// Whether `content` is what this pointer stands for.
    fn matches(&self, content: &[u8]) -> bool {
        content.len() as u64 == self.size && sha256_hex(content) == self.oid
    }
}

fn sha256_hex(content: &[u8]) -> String {
    Sha256::digest(content)
        .iter()
        .fold(String::with_capacity(64), |mut hex, b| {
            let _ = write!(hex, "{b:02x}");
            hex
        })
}

/// A repository's local Git LFS store, as `git lfs env` reports it.
#[derive(Debug)]
struct Store {
    /// `LocalMediaDir`: objects at `<oid[0..2]>/<oid[2..4]>/<oid>`.
    media: PathBuf,
    /// `TempDir`: on the same file system as `media`, for atomic renames.
    temp: PathBuf,
}

impl Store {
    fn object(&self, oid: &str) -> PathBuf {
        self.media.join(&oid[0..2]).join(&oid[2..4]).join(oid)
    }

    /// The pointer's content from the store; `None` when the object is
    /// absent or does not match the pointer.
    fn read(&self, pointer: &Pointer) -> Option<Vec<u8>> {
        fs::read(self.object(&pointer.oid))
            .ok()
            .filter(|content| pointer.matches(content))
    }

    /// Adds `content` (whose pointer is `pointer`) to the store. Objects are
    /// content-addressed: one already present is this content.
    fn write(&self, pointer: &Pointer, content: &[u8]) -> Result<(), String> {
        let object = self.object(&pointer.oid);
        if object.exists() {
            return Ok(());
        }
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let temp = self.temp.join(format!(
            "{}-{}-{}",
            pointer.oid,
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let parent = object.parent().ok_or("object path has no parent")?;
        fs::create_dir_all(&self.temp)
            .and_then(|()| fs::create_dir_all(parent))
            .and_then(|()| fs::write(&temp, content))
            .and_then(|()| fs::rename(&temp, &object))
            .map_err(|e| {
                let _ = fs::remove_file(&temp);
                format!("{}: {e}", object.display())
            })
    }
}

/// The LFS store of the repository holding `path`, looked up once per
/// directory. `None` outside a Git work tree or without git-lfs.
fn store_for(path: &Path) -> Option<Arc<Store>> {
    static STORES: OnceLock<Mutex<HashMap<PathBuf, Option<Arc<Store>>>>> = OnceLock::new();
    let (dir, _) = split(path)?;
    // Held across the lookup: parallel workers asking for the same
    // directory wait for one `git lfs env` instead of each running it.
    let mut stores = crate::observe::lock(STORES.get_or_init(Default::default));
    stores
        .entry(dir.to_path_buf())
        .or_insert_with(|| locate_store(dir).map(Arc::new))
        .clone()
}

fn locate_store(dir: &Path) -> Option<Store> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["lfs", "env"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let env = String::from_utf8_lossy(&output.stdout);
    let var = |name: &str| {
        env.lines()
            .find_map(|l| l.strip_prefix(name)?.strip_prefix('='))
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    Some(Store {
        media: var("LocalMediaDir")?,
        temp: var("TempDir")?,
    })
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

/// Pipes `pointer` through `git lfs smudge -- <path>` and returns the
/// content, fetching the object if the local store lacks it.
fn smudge(path: &Path, pointer: &[u8]) -> Result<Vec<u8>, String> {
    let (dir, name) = split(path).ok_or("path has no file name")?;
    let mut child = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["lfs", "smudge", "--"])
        .arg(name)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run git: {e}"))?;
    // Feed stdin from a thread: git could otherwise fill the stdout pipe
    // before it has read all of stdin, deadlocking both sides.
    let mut stdin = child.stdin.take().ok_or("git stdin unavailable")?;
    let input = pointer.to_vec();
    let feeder = std::thread::spawn(move || stdin.write_all(&input));
    let output = child
        .wait_with_output()
        .map_err(|e| format!("git lfs smudge: {e}"))?;
    feeder
        .join()
        .map_err(|_| "git lfs smudge: stdin writer panicked".to_string())?
        .map_err(|e| format!("git lfs smudge: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "git lfs smudge failed: {}",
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pointer_of_empty_content() {
        let pointer = Pointer::of(b"");
        assert_eq!(
            pointer.oid,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(pointer.size, 0);
    }

    #[test]
    fn pointer_encodes_as_git_lfs_clean_does() {
        let pointer = Pointer::of(b"hello\n");
        assert_eq!(
            String::from_utf8(pointer.encode()).unwrap(),
            "version https://git-lfs.github.com/spec/v1\n\
             oid sha256:5891b5b522d5df086d0ff0b110fbd9d21bb4fc7163af34d08286a2e846f6be03\n\
             size 6\n"
        );
    }

    #[test]
    fn pointer_round_trips() {
        let pointer = Pointer::of(b"golden");
        assert_eq!(Pointer::parse(&pointer.encode()), Some(pointer.clone()));
        assert!(pointer.matches(b"golden"));
        assert!(!pointer.matches(b"golder"));
    }

    #[test]
    fn pointers_this_module_cannot_resolve_are_left_to_git_lfs() {
        let with = |body: &str| {
            let mut bytes = LFS_POINTER_HEADER.to_vec();
            bytes.extend_from_slice(body.as_bytes());
            Pointer::parse(&bytes)
        };
        let oid = "5891b5b522d5df086d0ff0b110fbd9d21bb4fc7163af34d08286a2e846f6be03";
        assert!(with(&format!("oid sha256:{oid}\nsize 6\n")).is_some());
        assert!(
            with(&format!(
                "ext-0-foo sha256:{oid}\noid sha256:{oid}\nsize 6\n"
            ))
            .is_none()
        );
        assert!(with(&format!("oid sha512:{oid}\nsize 6\n")).is_none());
        assert!(with("oid sha256:short\nsize 6\n").is_none());
        assert!(with(&format!("oid sha256:{oid}\n")).is_none());
        assert!(Pointer::parse(b"\x89PNG\r\n").is_none());
    }

    #[test]
    fn store_writes_then_reads_an_object() {
        let root = std::env::temp_dir().join(format!(
            "hyohon-lfs-store-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let store = Store {
            media: root.join("objects"),
            temp: root.join("tmp"),
        };
        let pointer = Pointer::of(b"golden");
        assert_eq!(store.read(&pointer), None);
        store.write(&pointer, b"golden").unwrap();
        assert_eq!(store.read(&pointer).as_deref(), Some(&b"golden"[..]));
        assert!(store.object(&pointer.oid).starts_with(root.join("objects")));
        // A second write of the same content is a no-op.
        store.write(&pointer, b"golden").unwrap();
        let _ = fs::remove_dir_all(root);
    }
}
