//! The three operations of the app. They block, so run them on their own thread.

mod batch;
mod download;
mod merge;
#[cfg(all(test, unix))]
mod tests;

pub use batch::{batch_merge, BatchResult};
pub use download::{download, DownloadOptions};
pub use merge::{merge, MergeOptions};

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Log(String),
    DownloadProgress {
        percent: f64,
        eta: String,
    },
    BatchProgress {
        current: u32,
        total: u32,
        title: String,
        ok: bool,
    },
}

/// Receives the events of an operation, on the thread that runs it.
pub type Emit<'a> = &'a (dyn Fn(Event) + Sync);
