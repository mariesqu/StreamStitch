use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::core::error::AppError;
use crate::core::process::{self, CancelToken, Source};
use crate::core::tools::Tools;
use crate::engine::ytdlp::{self, add, number, text, Errors};
use crate::engine::{Container, EmitJob, JobEvent, Pick, SaveOptions, Saved, StreamKind};

/// Starts each line that yt-dlp prints for the app. JSON follows.
const FOR_APP: &str = "[streamstitch:";

const STREAM: &str = concat!(
    "download:[streamstitch:stream] ",
    r#"{"progress":%(progress.{status,downloaded_bytes,total_bytes,total_bytes_estimate,eta})j,"#,
    r#""info":%(info.{vcodec,acodec})j}"#
);
const STEP: &str = "postprocess:[streamstitch:step] %(progress.{postprocessor,status})j";
const TITLE: &str = "before_dl:[streamstitch:title] %(.{title,height,language})j";
const FILE: &str = "after_move:[streamstitch:file] %(filepath)j";

/// Saves what is at a link, with yt-dlp.
pub fn save(
    tools: &Tools,
    options: &SaveOptions,
    cancel: &CancelToken,
    emit: EmitJob,
) -> Result<Saved, AppError> {
    let ytdlp = tools.ytdlp.as_deref().ok_or(AppError::YtDlpNotFound)?;
    let args = arguments(tools, options)?;

    emit(JobEvent::Log(format!("Downloading from: {}", options.url)));

    let mut output = Output::default();
    let mut errors = Errors::default();
    let code = process::run(ytdlp, &args, cancel, &mut |source, line| {
        if source == Source::Stderr {
            errors.read(&line);
        } else if line.starts_with(FOR_APP) {
            if let Some(event) = output.read_for_app(&line) {
                emit(event);
            }
            return;
        } else {
            output.read_message(&line);
        }
        emit(JobEvent::Log(line));
    })?;
    errors.into_result(code).map_err(|error| match error {
        // One video of a playlist failed.
        AppError::Other(text) if !output.files.is_empty() => {
            let others = match output.files.len() {
                1 => "1 other video was saved".to_string(),
                count => format!("{count} other videos were saved"),
            };
            AppError::Other(format!("{text} ({others})"))
        }
        error => error,
    })?;
    output.saved()
}

fn arguments(tools: &Tools, options: &SaveOptions) -> Result<Vec<OsString>, AppError> {
    let mut folder = options.folder.to_string_lossy().replace('%', "%%");
    if cfg!(windows) {
        folder = folder.replace('\\', "/");
    }
    let mut args = Vec::new();
    // yt-dlp keeps a file that has the same name, whatever its quality. So a
    // version that was chosen gets a name of its own.
    let version = match options.pick {
        Pick::Usual { .. } => "",
        Pick::Chosen { .. } => "%(height& {}p|)s%(language& {}|)s",
    };
    let name = format!("{folder}/%(title)s{version}.%(ext)s");
    add(&mut args, &["-o", &name]);

    let format = match options.container {
        Container::Mp4 => "mp4",
        Container::Mkv => "mkv",
        Container::Mp3 => "mp3",
    };
    match &options.pick {
        Pick::Usual { max_height } => {
            let height = max_height.map(|height| height.to_string());
            ytdlp::add_usual_format(&mut args, format, height.as_deref());
        }
        Pick::Chosen { video, audio } => {
            let mp3 = format == "mp3" || video.is_none();
            let formats = match (video, audio) {
                (Some(video), Some(audio)) if !mp3 => format!("{video}+{audio}"),
                (_, Some(id)) | (Some(id), None) => id.clone(),
                (None, None) => {
                    let text = "Choose a video or a sound first.";
                    return Err(AppError::Other(text.to_string()));
                }
            };
            // `-f` takes the next argument even when it starts with `-`.
            add(&mut args, &["-f", &formats]);
            if mp3 {
                ytdlp::add_mp3(&mut args);
            } else {
                add(&mut args, &["--merge-output-format", format]);
            }
        }
    }

    ytdlp::add_access(&mut args, tools, options.cookie_browser.as_deref());
    // `--print` alone would only simulate, and hide the messages.
    add(&mut args, &["--no-simulate", "--no-quiet"]);
    add(&mut args, &["--progress-template", STREAM]);
    add(&mut args, &["--progress-template", STEP]);
    add(&mut args, &["--print", TITLE, "--print", FILE]);
    add(&mut args, &["--no-playlist", "--progress", "--newline"]);
    ytdlp::add_url(&mut args, &options.url);
    Ok(args)
}

/// What yt-dlp has said so far.
#[derive(Default)]
struct Output {
    /// The files that were there before.
    old: Vec<PathBuf>,
    files: Vec<PathBuf>,
    /// Something was downloaded for the current title.
    streamed: bool,
}

impl Output {
    fn read_message(&mut self, line: &str) {
        let path = line
            .strip_prefix("[download] ")
            .and_then(|line| line.strip_suffix(" has already been downloaded"));
        self.old.extend(path.map(PathBuf::from));
    }

    fn read_for_app(&mut self, line: &str) -> Option<JobEvent> {
        let (kind, json) = line.strip_prefix(FOR_APP)?.split_once("] ")?;
        let data = ytdlp::parse_json(json)?;
        match kind {
            "title" => {
                self.streamed = false;
                Some(JobEvent::Title {
                    title: text(&data["title"])?,
                    height: number(&data["height"]).map(|height| height as u32),
                    language: text(&data["language"]),
                })
            }
            "stream" => {
                self.streamed = true;
                stream(&data["progress"], &data["info"])
            }
            "step" => {
                let joins = matches!(
                    data["postprocessor"].as_str(),
                    Some("Merger" | "ExtractAudio")
                );
                // An MP3 that is already there goes through ExtractAudio too.
                let starts = data["status"] == "started" && self.streamed;
                (joins && starts).then_some(JobEvent::Joining)
            }
            "file" => {
                // Two videos of a playlist can have the same name.
                let file = PathBuf::from(data.as_str()?);
                if !self.files.contains(&file) {
                    self.files.push(file);
                }
                None
            }
            _ => None,
        }
    }

    fn saved(self) -> Result<Saved, AppError> {
        let Some(path) = self.files.last().cloned() else {
            let text = "yt-dlp did not save any file.";
            return Err(AppError::Other(text.to_string()));
        };
        Ok(Saved {
            path,
            size: self.files.iter().map(|file| size_of(file)).sum(),
            files: self.files.len() as u32,
            already_there: self.files.iter().all(|file| self.old.contains(file)),
            repaired: false,
        })
    }
}

fn stream(progress: &Value, info: &Value) -> Option<JobEvent> {
    let total = number(&progress["total_bytes"]);
    let done = progress["status"] == "finished";
    // A stream that was already there has a total only.
    let received = number(&progress["downloaded_bytes"]).or(total.filter(|_| done))?;
    let is_none = |codec: &str| info[codec] == "none";
    Some(JobEvent::Stream {
        kind: match (is_none("vcodec"), is_none("acodec")) {
            (true, false) => StreamKind::Audio,
            (false, true) => StreamKind::Video,
            _ => StreamKind::Both,
        },
        received,
        // The first estimates of a stream in parts can be far too small.
        total: total
            .or_else(|| number(&progress["total_bytes_estimate"]))
            .filter(|total| *total >= received),
        eta: number(&progress["eta"]),
        done,
    })
}

pub(super) fn size_of(file: &Path) -> u64 {
    file.metadata().map_or(0, |meta| meta.len())
}
