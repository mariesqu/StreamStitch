use serde::Serialize;
use std::path::Path;
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct CachePair {
    pub video_path: String,
    pub audio_path: String,
    pub title: String,
}

/// Walk a bilibili cache directory and find video.m4s + audio.m4s pairs.
/// Reads index.json / entry.json for video titles.
pub fn scan_cache_folder(folder: &str) -> Vec<CachePair> {
    let mut pairs = Vec::new();

    for entry in WalkDir::new(folder).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_dir() {
            continue;
        }

        let dir = entry.path();
        let video = dir.join("video.m4s");
        let audio = dir.join("audio.m4s");

        if !video.exists() || !audio.exists() {
            // Try case-insensitive matching
            let (v, a) = find_m4s_pair_case_insensitive(dir);
            if v.is_none() || a.is_none() {
                continue;
            }
            let video_path = v.unwrap();
            let audio_path = a.unwrap();
            let title = find_title(dir);

            pairs.push(CachePair {
                video_path: video_path.to_string_lossy().to_string(),
                audio_path: audio_path.to_string_lossy().to_string(),
                title,
            });
            continue;
        }

        let title = find_title(dir);

        pairs.push(CachePair {
            video_path: video.to_string_lossy().to_string(),
            audio_path: audio.to_string_lossy().to_string(),
            title,
        });
    }

    pairs
}

fn find_m4s_pair_case_insensitive(dir: &Path) -> (Option<std::path::PathBuf>, Option<std::path::PathBuf>) {
    let mut video = None;
    let mut audio = None;

    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name == "video.m4s" {
                video = Some(entry.path());
            } else if name == "audio.m4s" {
                audio = Some(entry.path());
            }
        }
    }

    (video, audio)
}

fn find_title(dir: &Path) -> String {
    // Check current dir and parent for metadata JSON
    for check_dir in &[dir.to_path_buf(), dir.parent().unwrap_or(dir).to_path_buf()] {
        for json_file in &["index.json", "entry.json"] {
            let path = check_dir.join(json_file);
            if let Ok(content) = std::fs::read_to_string(&path) {
                if let Ok(data) = serde_json::from_str::<serde_json::Value>(&content) {
                    for key in &["title", "name", "videoTitle"] {
                        if let Some(serde_json::Value::String(title)) = data.get(*key) {
                            if !title.is_empty() {
                                return title.clone();
                            }
                        }
                    }
                }
            }
        }
    }

    // Fallback to directory name
    dir.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "Unknown".to_string())
}
