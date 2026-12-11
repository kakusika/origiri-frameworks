//! Sidebar entries: standard user folders (`directories::UserDirs`) and
//! user-added bookmarks.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceGroup {
    /// Home, standard user directories, and filesystem root.
    Storage,
    /// Bookmarks added by the user.
    Bookmark,
}

impl PlaceGroup {
    pub fn header(self) -> &'static str {
        match self {
            Self::Storage => "Places",
            Self::Bookmark => "Bookmarks",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub name: String,
    pub path: PathBuf,
    pub group: PlaceGroup,
}

impl Place {
    pub fn can_remove(&self) -> bool {
        self.group == PlaceGroup::Bookmark
    }
}

/// Home and the standard user folders available on this system, followed by `/`.
pub fn storage_places() -> Vec<Place> {
    let mut places = Vec::new();
    if let Some(dirs) = directories::UserDirs::new() {
        places.push(Place {
            name: "Home".into(),
            path: dirs.home_dir().to_path_buf(),
            group: PlaceGroup::Storage,
        });
        let named: [(&str, Option<&Path>); 6] = [
            ("Desktop", dirs.desktop_dir()),
            ("Documents", dirs.document_dir()),
            ("Downloads", dirs.download_dir()),
            ("Pictures", dirs.picture_dir()),
            ("Videos", dirs.video_dir()),
            ("Music", dirs.audio_dir()),
        ];
        for (name, dir) in named {
            if let Some(dir) = dir {
                places.push(Place {
                    name: name.into(),
                    path: dir.to_path_buf(),
                    group: PlaceGroup::Storage,
                });
            }
        }
    }
    #[cfg(unix)]
    places.push(Place {
        name: "Root".into(),
        path: PathBuf::from("/"),
        group: PlaceGroup::Storage,
    });
    places
}
