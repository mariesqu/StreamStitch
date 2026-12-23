use thiserror::Error;

#[derive(Error, Debug)]
pub enum AppError {
    #[error("yt-dlp not found. Install it or check your PATH.")]
    YtDlpNotFound,

    #[error("FFmpeg not found. Install it or check your PATH.")]
    FfmpegNotFound,

    #[error("Process failed with exit code {0}: {1}")]
    ProcessFailed(i32, String),

    #[error("File not found: {0}")]
    FileNotFound(String),

    #[error("Operation cancelled")]
    Cancelled,

    #[error("This video needs you to be signed in")]
    SignInNeeded,

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("{0}")]
    Other(String),
}
