use std::path::{Path, PathBuf};

use walkdir::WalkDir;

use crate::core::error::AppError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachePair {
    pub video_path: PathBuf,
    pub audio_path: PathBuf,
    pub title: String,
}

/// Finds the folders of a bilibili cache that hold a video.m4s and an
/// audio.m4s, and reads their titles from index.json or entry.json.
pub fn scan(folder: &Path) -> Result<Vec<CachePair>, AppError> {
    if !folder.is_dir() {
        return Err(AppError::FileNotFound(folder.display().to_string()));
    }

    // A folder that cannot be read is not an empty one.
    std::fs::read_dir(folder)?;

    let mut pairs = Vec::new();
    for entry in WalkDir::new(folder).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_dir() {
            continue;
        }
        if let Some((video_path, audio_path)) = find_pair(entry.path()) {
            pairs.push(CachePair {
                video_path,
                audio_path,
                title: find_title(entry.path()),
            });
        }
    }
    Ok(pairs)
}

fn find_pair(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let video = dir.join("video.m4s");
    let audio = dir.join("audio.m4s");
    if video.exists() && audio.exists() {
        return Some((video, audio));
    }

    // The same names in another case.
    let mut video = None;
    let mut audio = None;
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        match entry.file_name().to_string_lossy().to_lowercase().as_str() {
            "video.m4s" => video = Some(entry.path()),
            "audio.m4s" => audio = Some(entry.path()),
            _ => {}
        }
    }
    video.zip(audio)
}

/// Looks in the folder, then in its parent. Falls back to the folder name.
fn find_title(dir: &Path) -> String {
    for folder in [dir, dir.parent().unwrap_or(dir)] {
        for file in ["index.json", "entry.json"] {
            let Ok(content) = std::fs::read_to_string(folder.join(file)) else {
                continue;
            };
            let Ok(data) = serde_json::from_str::<serde_json::Value>(&content) else {
                continue;
            };
            for key in ["title", "name", "videoTitle"] {
                match data.get(key).and_then(|v| v.as_str()) {
                    Some(title) if !title.is_empty() => return title.to_string(),
                    _ => {}
                }
            }
        }
    }

    dir.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "Unknown".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn pair_in(dir: &Path, video: &str, audio: &str) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join(video), "v").unwrap();
        fs::write(dir.join(audio), "a").unwrap();
    }

    fn scan_sorted(folder: &Path) -> Vec<CachePair> {
        let mut pairs = scan(folder).unwrap();
        pairs.sort_by(|a, b| a.title.cmp(&b.title));
        pairs
    }

    #[test]
    fn finds_pairs_and_their_titles() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        // Title in the same folder.
        pair_in(&root.join("one/80"), "video.m4s", "audio.m4s");
        fs::write(root.join("one/80/index.json"), r#"{"title":"A index"}"#).unwrap();
        // Title in the parent folder. An empty or missing key is skipped.
        pair_in(&root.join("two/80"), "video.m4s", "audio.m4s");
        fs::write(root.join("two/80/index.json"), r#"{"title":"","x":1}"#).unwrap();
        fs::write(root.join("two/entry.json"), r#"{"videoTitle":"B entry"}"#).unwrap();
        // No metadata: the folder name.
        pair_in(&root.join("three/C folder"), "video.m4s", "audio.m4s");
        // Not a pair.
        fs::create_dir_all(root.join("four")).unwrap();
        fs::write(root.join("four/video.m4s"), "v").unwrap();

        let pairs = scan_sorted(root);
        let titles: Vec<_> = pairs.iter().map(|p| p.title.as_str()).collect();
        assert_eq!(titles, ["A index", "B entry", "C folder"]);
        assert_eq!(pairs[0].video_path, root.join("one/80/video.m4s"));
        assert_eq!(pairs[0].audio_path, root.join("one/80/audio.m4s"));
    }

    #[test]
    fn names_are_case_insensitive() {
        let tmp = tempfile::tempdir().unwrap();
        pair_in(&tmp.path().join("up"), "VIDEO.M4S", "Audio.m4s");

        let pairs = scan(tmp.path()).unwrap();
        assert_eq!(pairs.len(), 1);
        assert_eq!(pairs[0].title, "up");
        assert_eq!(fs::read(&pairs[0].video_path).unwrap(), b"v");
        assert_eq!(fs::read(&pairs[0].audio_path).unwrap(), b"a");
    }

    #[test]
    fn a_missing_folder_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        let missing = tmp.path().join("nope");
        let err = scan(&missing).unwrap_err();
        assert_eq!(
            err.to_string(),
            format!("File not found: {}", missing.display())
        );
    }
}
