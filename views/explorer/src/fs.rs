//! Directory listing behind a trait, so the picker's model is testable without a disk.

use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::filter::Filter;

/// One directory entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub is_symlink: bool,
    /// A symlink whose target is gone.
    pub is_broken_link: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

impl Entry {
    pub fn is_hidden(&self) -> bool {
        self.name.starts_with('.')
    }
}

/// Where the picker reads directories from.
pub trait DirSource {
    /// The entries of `dir`, in no particular order.
    fn list(&self, dir: &Path) -> io::Result<Vec<Entry>>;
    fn exists(&self, path: &Path) -> bool;
    fn is_dir(&self, path: &Path) -> bool;
    /// Creates one folder (its parent must exist).
    fn create_dir(&self, path: &Path) -> io::Result<()>;
}

/// The real file system.
#[derive(Debug, Default, Clone, Copy)]
pub struct StdFs;

impl DirSource for StdFs {
    fn list(&self, dir: &Path) -> io::Result<Vec<Entry>> {
        let mut out = Vec::new();
        for item in std::fs::read_dir(dir)? {
            let Ok(item) = item else { continue };
            let path = item.path();
            let is_symlink = item.file_type().map(|t| t.is_symlink()).unwrap_or(false);
            // `metadata` follows symlinks; a broken link has none.
            let meta = std::fs::metadata(&path).ok();
            out.push(Entry {
                is_broken_link: is_symlink && meta.is_none(),
                name: item.file_name().to_string_lossy().into_owned(),
                is_dir: meta.as_ref().is_some_and(|m| m.is_dir()),
                is_symlink,
                size: meta.as_ref().map_or(0, |m| m.len()),
                modified: meta.and_then(|m| m.modified().ok()),
                path,
            });
        }
        Ok(out)
    }

    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn is_dir(&self, path: &Path) -> bool {
        path.is_dir()
    }

    fn create_dir(&self, path: &Path) -> io::Result<()> {
        std::fs::create_dir(path)
    }
}

/// What a listing keeps.
#[derive(Debug, Clone, Copy)]
pub struct ListOptions<'a> {
    pub show_hidden: bool,
    /// Only directories (folder picking).
    pub dirs_only: bool,
    /// Files must match; directories always pass.
    pub filter: &'a Filter,
}

/// Directories first, then files, each by case-insensitive name (natural order for digits).
pub fn sort_entries(entries: &mut [Entry]) {
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| natural_cmp(&a.name, &b.name))
    });
}

/// Applies hidden / directory / extension filtering, then sorts.
pub fn refine(mut entries: Vec<Entry>, opts: ListOptions<'_>) -> Vec<Entry> {
    entries.retain(|e| {
        (opts.show_hidden || !e.is_hidden())
            && if e.is_dir {
                true
            } else {
                !opts.dirs_only && opts.filter.matches(&e.name)
            }
    });
    sort_entries(&mut entries);
    entries
}

/// Case-insensitive comparison where runs of digits compare by value (`a2` < `a10`).
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let mut ai = a.chars().peekable();
    let mut bi = b.chars().peekable();
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let take = |it: &mut std::iter::Peekable<std::str::Chars<'_>>| {
                    let mut s = String::new();
                    while let Some(c) = it.peek().copied().filter(char::is_ascii_digit) {
                        s.push(c);
                        it.next();
                    }
                    s
                };
                let (na, nb) = (take(&mut ai), take(&mut bi));
                let (ta, tb) = (na.trim_start_matches('0'), nb.trim_start_matches('0'));
                let ord = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
                if ord != std::cmp::Ordering::Equal {
                    return ord;
                }
            }
            (Some(x), Some(y)) => {
                let ord = x.to_lowercase().cmp(y.to_lowercase());
                if ord != std::cmp::Ordering::Equal {
                    return ord;
                }
                ai.next();
                bi.next();
            }
        }
    }
}
