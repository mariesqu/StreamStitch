//! What the window's jobs are made of: their events, options and results.

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
pub enum JobEvent {
    Log(String),
    Title {
        title: String,
        height: Option<u32>,
        language: Option<String>,
    },
    Stream {
        kind: StreamKind,
        /// Bytes.
        received: u64,
        total: Option<u64>,
        /// Seconds.
        eta: Option<u64>,
        done: bool,
    },
    /// Both streams are here, or a merge started.
    Joining,
    /// From `join_folder` only.
    PairStarted {
        index: usize,
    },
    /// From `join_folder` only.
    PairFinished {
        index: usize,
        result: Result<Saved, String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamKind {
    Video,
    Audio,
    /// One file that has the two.
    Both,
}

/// Receives the events of a job, on the thread that runs it.
pub type EmitJob<'a> = &'a (dyn Fn(JobEvent) + Sync);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Container {
    Mp4,
    Mkv,
    Mp3,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    Usual {
        max_height: Option<u32>,
    },
    /// The ids yt-dlp gives to formats. Audio only is always saved as MP3.
    Chosen {
        video: Option<String>,
        audio: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveOptions {
    pub url: String,
    pub folder: PathBuf,
    pub container: Container,
    pub pick: Pick,
    pub cookie_browser: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Saved {
    /// The last file, when there are several.
    pub path: PathBuf,
    /// Bytes.
    pub size: u64,
    /// More than one when the link is a whole playlist.
    pub files: u32,
    pub already_there: bool,
    pub repaired: bool,
}

/// How many pairs of a folder were joined.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FolderResult {
    pub ok: u32,
    pub failed: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LinkInfo {
    pub title: String,
    /// Seconds.
    pub duration: Option<f64>,
    /// One per height, best first.
    pub videos: Vec<VideoChoice>,
    /// One per language.
    pub audios: Vec<AudioChoice>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoChoice {
    pub id: String,
    pub height: Option<u32>,
    pub size: Option<u64>,
    pub has_audio: bool,
    /// What it stays when nothing is joined to it.
    pub extension: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioChoice {
    pub id: String,
    pub language: Option<String>,
    pub size: Option<u64>,
}
