//! The operations of the app. They block, so run them on their own thread.

mod job;
mod join;
mod look_up;
mod place;
mod save;
#[cfg(all(test, unix))]
mod tests;
mod update;
mod ytdlp;

pub use job::{
    AudioChoice, Container, EmitJob, FolderResult, JobEvent, LinkInfo, Pick, SaveOptions, Saved,
    StreamKind, VideoChoice,
};
pub use join::{join, join_folder, needs_repair};
pub use look_up::look_up;
pub use place::Place;
pub use save::save;
pub use update::{update_ytdlp, Update, UpdateOptions, YTDLP_RELEASES};

/// What an update of yt-dlp says while it goes on.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Log(String),
    UpdateProgress { percent: f64 },
}

/// Receives the events of an update, on the thread that runs it.
pub type Emit<'a> = &'a (dyn Fn(Event) + Sync);
