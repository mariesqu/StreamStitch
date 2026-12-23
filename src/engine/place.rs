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
    names: Names,
    /// Where the unfinished files are. A new try goes on with them. Deleted
    /// with the last clone.
    unfinished: Arc<Mutex<Option<TempDir>>>,
}

impl Place {
    /// For another row of the same list.
    pub fn beside(&self) -> Self {
        Self {
            names: self.names.clone(),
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

    /// Gives the file to this link. Returns 1, or the number that its name
    /// needs because it belongs to another link.
    pub(super) fn claim(&self, file: &Path, url: &str) -> u32 {
        let mut names = self.names.0.lock().unwrap();
        let is_free = |number: &u32| {
            let file = numbered(file, *number);
            match names.get(&key(&file)) {
                Some(owner) if owner.url == url => true,
                Some(owner) if owner.running || file.exists() => false,
                // One that was there before the app started may well be the
                // same video, and yt-dlp then keeps it.
                _ => *number == 1 || !file.exists(),
            }
        };
        let number = (1..).find(is_free).unwrap_or(1);
        let owner = Owner {
            url: url.into(),
            running: true,
        };
        names.insert(key(&numbered(file, number)), owner);
        number
    }

    /// The link does not run any more.
    pub(super) fn release(&self, url: &str, saved: bool) {
        let mut names = self.names.0.lock().unwrap();
        names.retain(|_, owner| owner.url != url || !owner.running || saved);
        for owner in names.values_mut().filter(|owner| owner.url == url) {
            owner.running = false;
        }
    }
}

/// Which link each file belongs to.
#[derive(Clone, Default)]
struct Names(Arc<Mutex<HashMap<String, Owner>>>);

struct Owner {
    url: String,
    running: bool,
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

    #[test]
    fn a_name_belongs_to_one_link() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("Same.mp4");
        let a = Place::default();
        let b = a.beside();
        assert_eq!(a.claim(&file, "a"), 1);
        assert_eq!(b.claim(&tmp.path().join("same.MP4"), "b"), 2);
        // Tried again.
        a.release("a", false);
        assert_eq!(a.claim(&file, "a"), 1);

        std::fs::write(&file, "a").unwrap();
        a.release("a", true);
        assert_eq!(b.claim(&file, "c"), 3);
        // The same link again finds its own file.
        assert_eq!(a.beside().claim(&file, "a"), 1);
        a.release("a", true);
        // The person deleted it.
        std::fs::remove_file(&file).unwrap();
        assert_eq!(b.claim(&file, "d"), 1);
    }

    #[test]
    fn a_file_from_before_may_be_the_same_video() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("Same.mp4");
        std::fs::write(&file, "before").unwrap();
        std::fs::write(tmp.path().join("Same (2).mp4"), "before").unwrap();
        let place = Place::default();
        assert_eq!(place.claim(&file, "a"), 1);
        assert_eq!(place.claim(&file, "b"), 3);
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
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
    }
}
