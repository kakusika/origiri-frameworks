//! Expandable folder+file tree rooted at the current directory, flattened into rows.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

use crate::filter::Filter;
use crate::fs::{DirSource, Entry, ListOptions, refine};

/// One visible row of the main tree view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeRow {
    pub path: PathBuf,
    pub name: String,
    pub depth: usize,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub is_broken_link: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub expanded: bool,
}

pub struct ExplorerTree {
    source: Rc<dyn DirSource>,
    root: PathBuf,
    expanded: HashSet<PathBuf>,
    /// Raw listings cached per directory; `reload` drops them.
    cache: HashMap<PathBuf, Vec<Entry>>,
    pub show_hidden: bool,
    pub dirs_only: bool,
    pub filter: Filter,
}

impl ExplorerTree {
    pub fn new(source: Rc<dyn DirSource>, root: impl Into<PathBuf>) -> Self {
        Self {
            source,
            root: root.into(),
            expanded: HashSet::new(),
            cache: HashMap::new(),
            show_hidden: false,
            dirs_only: false,
            filter: Filter::all(),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Switches the tree root to `new_root` (clearing expansion state).
    pub fn set_root(&mut self, new_root: impl Into<PathBuf>) {
        self.root = new_root.into();
        self.expanded.clear();
    }

    pub fn is_expanded(&self, path: &Path) -> bool {
        self.expanded.contains(path)
    }

    /// Forgets every cached listing (the disk changed).
    pub fn reload(&mut self) {
        self.cache.clear();
    }

    pub fn expand(&mut self, path: &Path) {
        if self.source.is_dir(path) {
            self.expanded.insert(path.to_path_buf());
        }
    }

    pub fn collapse(&mut self, path: &Path) {
        self.expanded.remove(path);
    }

    pub fn toggle(&mut self, path: &Path) {
        if self.is_expanded(path) {
            self.collapse(path);
        } else {
            self.expand(path);
        }
    }

    fn children(&mut self, dir: &Path) -> Result<Vec<Entry>, String> {
        let raw = match self.cache.get(dir) {
            Some(raw) => raw.clone(),
            None => {
                let raw = self
                    .source
                    .list(dir)
                    .map_err(|e| format!("Cannot read {}: {e}", dir.display()))?;
                self.cache.insert(dir.to_path_buf(), raw.clone());
                raw
            }
        };
        Ok(refine(
            raw,
            ListOptions {
                show_hidden: self.show_hidden,
                dirs_only: self.dirs_only,
                filter: &self.filter,
            },
        ))
    }

    /// Returns an error if the root directory itself could not be listed.
    pub fn root_error(&mut self) -> Option<String> {
        let root = self.root.clone();
        self.children(&root).err()
    }

    /// The visible rows under `root`, starting at depth 0.
    pub fn rows(&mut self) -> Vec<TreeRow> {
        let root = self.root.clone();
        let mut rows = Vec::new();
        self.push_children(&root, 0, &mut rows);
        rows
    }

    fn push_children(&mut self, dir: &Path, depth: usize, rows: &mut Vec<TreeRow>) {
        let Ok(entries) = self.children(dir) else {
            return;
        };
        for e in entries {
            let expanded = e.is_dir && self.expanded.contains(&e.path);
            rows.push(TreeRow {
                path: e.path.clone(),
                name: e.name,
                depth,
                is_dir: e.is_dir,
                is_symlink: e.is_symlink,
                is_broken_link: e.is_broken_link,
                size: e.size,
                modified: e.modified,
                expanded,
            });
            if expanded {
                self.push_children(&e.path, depth + 1, rows);
            }
        }
    }

    /// Left arrow: collapses an open folder, otherwise moves to its parent row
    /// (when that parent is still inside the displayed tree).
    pub fn key_left(&mut self, path: &Path) -> Option<PathBuf> {
        if self.is_expanded(path) {
            self.collapse(path);
            return None;
        }
        let parent = path.parent()?;
        if parent != self.root && parent.starts_with(&self.root) {
            Some(parent.to_path_buf())
        } else {
            None
        }
    }

    /// Right arrow: opens a closed folder, otherwise moves to its first child.
    pub fn key_right(&mut self, path: &Path) -> Option<PathBuf> {
        if !self.source.is_dir(path) {
            return None;
        }
        if !self.is_expanded(path) {
            self.expand(path);
            return None;
        }
        self.children(path)
            .ok()
            .and_then(|v| v.first().map(|e| e.path.clone()))
    }
}
