//! Where the downloads of one list go, so that they keep out of each other's
//! way: yt-dlp names a file by its title only, and titles repeat.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use tempfile::TempDir;

/// Belongs to one row and is used for each of its tries. Clones share it.
#[derive(Clone, Default)]
pub struct Place {
    saved: Files,
    /// Where the row downloads to. A new try goes on with what is there.
    /// Deleted with the last clone.
    unfinished: Arc<Mutex<Option<TempDir>>>,
}

/// The files that the rows of the list have saved or found, with their links.
type Files = Arc<Mutex<HashMap<String, String>>>;

impl Place {
    /// For another row of the same list.
    pub fn beside(&self) -> Self {
        Self {
            saved: self.saved.clone(),
            unfinished: Arc::default(),
        }
    }

    /// Deletes the unfinished files.
    pub fn clear(&self) {
        self.unfinished.lock().unwrap().take();
    }

    /// The name of a folder inside `folder`, on the same disk: a finished file
    /// only has to be moved.
    pub(super) fn unfinished_in(&self, folder: &Path) -> io::Result<String> {
        let mut unfinished = self.unfinished.lock().unwrap();
        let fits = |dir: &TempDir| dir.path().parent() == Some(folder) && dir.path().is_dir();
        if !unfinished.as_ref().is_some_and(fits) {
            let new = tempfile::Builder::new()
                .prefix(".streamstitch-")
                .tempdir_in(folder)?;
            *unfinished = Some(new);
        }
        let name = unfinished.as_ref().and_then(|dir| dir.path().file_name());
        Ok(name.unwrap_or_default().to_string_lossy().into_owned())
    }

    /// Finds the video of this link if it is there already. `file` is its name
    /// without a number.
    pub(super) fn find(&self, file: &Path, url: &str) -> Option<PathBuf> {
        let mut saved = self.saved.lock().unwrap();
        for number in 1.. {
            let file = numbered(file, number);
            if !file.exists() {
                return None;
            }
            match saved.get(&key(&file)) {
                Some(owner) if owner == url => return Some(file),
                // From before the app started: it may well be the same video.
                // The next link with this title is another one.
                None if number == 1 => {
                    saved.insert(key(&file), url.into());
                    return Some(file);
                }
                _ => {}
            }
        }
        None
    }

    /// Moves a finished file into `folder`, and never over another one.
    pub(super) fn put(&self, made: &Path, folder: &Path, url: &str) -> io::Result<PathBuf> {
        // Held until the file is there, so that no other row takes the name.
        let mut saved = self.saved.lock().unwrap();
        let file = folder.join(made.file_name().unwrap_or_default());
        let free = (1..).map(|number| numbered(&file, number));
        let file = free.into_iter().find(|file| !file.exists()).unwrap_or(file);
        std::fs::rename(made, &file)?;
        saved.insert(key(&file), url.into());
        Ok(file)
    }
}

/// Windows and macOS do not tell `a` from `A`.
fn key(file: &Path) -> String {
    file.to_string_lossy().to_lowercase()
}

fn numbered(file: &Path, number: u32) -> PathBuf {
    if number == 1 {
        return file.to_path_buf();
    }
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let extension = file.extension().unwrap_or_default().to_string_lossy();
    file.with_file_name(format!("{stem} ({number}).{extension}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_file_never_replaces_another() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("Same.mp4");
        let first = Place::default();
        for (url, name) in [
            ("a", "Same.mp4"),
            ("b", "Same (2).mp4"),
            ("c", "Same (3).mp4"),
        ] {
            let place = first.beside();
            assert_eq!(place.find(&file, url), None);
            let work = tmp.path().join(place.unfinished_in(tmp.path()).unwrap());
            fs::write(work.join("Same.mp4"), url).unwrap();
            let put = place.put(&work.join("Same.mp4"), tmp.path(), url).unwrap();
            assert_eq!(put, tmp.path().join(name));
            assert_eq!(fs::read_to_string(&put).unwrap(), url);
            // The same link finds its own.
            assert_eq!(first.find(&file, url), Some(put));
        }
        assert_eq!(fs::read_to_string(&file).unwrap(), "a");
    }

    #[test]
    fn a_file_from_before_may_be_the_same_video() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("Same.mp4");
        fs::write(&file, "before").unwrap();
        fs::write(tmp.path().join("Same (2).mp4"), "before").unwrap();
        let list = Place::default();
        assert_eq!(list.find(&file, "a"), Some(file.clone()));
        // But not the same as two different ones.
        assert_eq!(list.beside().find(&file, "b"), None);
        let made = tmp.path().join("work/Same.mp4");
        fs::create_dir(tmp.path().join("work")).unwrap();
        fs::write(&made, "b").unwrap();
        let put = list.put(&made, tmp.path(), "b").unwrap();
        assert_eq!(put, tmp.path().join("Same (3).mp4"));
        assert_eq!(list.find(&file, "a"), Some(file));
    }

    #[test]
    fn unfinished_files_are_kept_for_the_next_try_only() {
        let tmp = tempfile::tempdir().unwrap();
        let place = Place::default();
        let name = place.unfinished_in(tmp.path()).unwrap();
        assert!(tmp.path().join(&name).is_dir());
        assert_eq!(place.clone().unfinished_in(tmp.path()).unwrap(), name);
        assert_ne!(place.beside().unfinished_in(tmp.path()).unwrap(), name);
        drop(place);
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
    }
}
