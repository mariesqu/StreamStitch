use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::core::error::AppError;
use crate::core::process::{self, CancelToken, Source};
use crate::core::tools::Tools;
use crate::engine::ytdlp::{self, add, number, text, Errors};
use crate::engine::{Container, EmitJob, JobEvent, Pick, Place, SaveOptions, Saved, StreamKind};

/// Starts each line that yt-dlp prints for the app. JSON follows.
const FOR_APP: &str = "[streamstitch:";

const STREAM: &str = concat!(
    "download:[streamstitch:stream] ",
    r#"{"progress":%(progress.{status,downloaded_bytes,total_bytes,total_bytes_estimate,eta})j,"#,
    r#""info":%(info.{vcodec,acodec})j}"#
);
const STEP: &str = "postprocess:[streamstitch:step] %(progress.{postprocessor,status})j";
const TITLE: &str =
    "before_dl:[streamstitch:title] %(.{title,height,language,filename,playlist_count,playlist_index})j";
const FILE: &str = "after_move:[streamstitch:file] %(filepath)j";

/// Saves what is at a link, with yt-dlp.
pub fn save(
    tools: &Tools,
    options: &SaveOptions,
    place: &Place,
    cancel: &CancelToken,
    emit: EmitJob,
) -> Result<Saved, AppError> {
    let ytdlp = tools.ytdlp.as_deref().ok_or(AppError::YtDlpNotFound)?;
    if tools.ffmpeg.is_none() && needs_ffmpeg(options) {
        return Err(AppError::FfmpegNotFound);
    }
    std::fs::create_dir_all(&options.folder)?;
    let unfinished = place.unfinished_in(&options.folder)?;

    emit(JobEvent::Log(format!("Downloading from: {}", options.url)));

    let try_as = |is_playlist| {
        let args = arguments(tools, options, &unfinished, is_playlist)?;
        attempt(ytdlp, &args, options, place, is_playlist, cancel, emit)
    };
    let result = match try_as(false) {
        Ok(None) => try_as(true).map(|saved| saved.unwrap_or_default()),
        result => result.map(|saved| saved.unwrap_or_default()),
    };
    match result {
        Ok(saved) => {
            tell_other_format(options, &saved, emit);
            place.clear();
            Ok(saved)
        }
        // There is no such single file, and nothing to join two with.
        Err(AppError::Other(text))
            if tools.ffmpeg.is_none() && text.contains("Requested format is not available") =>
        {
            Err(AppError::FfmpegNotFound)
        }
        Err(error) => Err(error),
    }
}

/// Says that the file is not in the format that was asked for.
fn tell_other_format(options: &SaveOptions, saved: &Saved, emit: EmitJob) {
    let asked = match options.container {
        Container::Mp4 => "MP4",
        Container::Mkv => "MKV",
        Container::Mp3 => return,
    };
    let is_audio = matches!(options.pick, Pick::Chosen { video: None, .. });
    let extension = saved.path.extension().unwrap_or_default();
    let got = extension.to_string_lossy().to_uppercase();
    if !is_audio && got != asked {
        let text = format!("The site has this as {got}, not {asked}. It was kept as it is.");
        emit(JobEvent::Log(text));
    }
}

fn needs_ffmpeg(options: &SaveOptions) -> bool {
    let joins = matches!(
        options.pick,
        Pick::Chosen { video: None, .. } | Pick::Chosen { audio: Some(_), .. }
    );
    joins || options.container == Container::Mp3
}

/// What stops yt-dlp before its end.
enum Stop {
    /// The video is there already.
    There(PathBuf),
    Playlist,
}

/// `None` when the link is a playlist and should be tried as one.
fn attempt(
    ytdlp: &Path,
    args: &[OsString],
    options: &SaveOptions,
    place: &Place,
    is_playlist: bool,
    cancel: &CancelToken,
    emit: EmitJob,
) -> Result<Option<Saved>, AppError> {
    let mut output = Output::default();
    let mut errors = Errors::default();
    let mut stop = None;
    let this_attempt = cancel.part();
    let result = process::run(ytdlp, args, &this_attempt, &mut |source, line| {
        if stop.is_some() {
            return;
        }
        if source == Source::Stderr {
            errors.read(&line);
        } else if line.starts_with(FOR_APP) {
            let event = output.read_for_app(&line);
            if let Some(name) = output.name.take().filter(|_| !is_playlist) {
                stop = match name {
                    None => Some(Stop::Playlist),
                    Some(name) => {
                        let file = options.folder.join(converted(name, args));
                        place.find(&file, &options.url).map(Stop::There)
                    }
                };
                if stop.is_some() {
                    this_attempt.cancel();
                }
            }
            // A playlist starts again, and says its first title again.
            if let Some(event) = event.filter(|_| !matches!(stop, Some(Stop::Playlist))) {
                emit(event);
            }
            return;
        } else {
            output.read_message(&line);
        }
        emit(JobEvent::Log(line));
    });
    if cancel.is_cancelled() {
        return Err(AppError::Cancelled);
    }
    match stop {
        Some(Stop::Playlist) => return Ok(None),
        Some(Stop::There(path)) => {
            return Ok(Some(Saved {
                size: size_of(&path),
                path,
                files: 1,
                already_there: true,
                repaired: false,
            }))
        }
        None => {}
    }
    errors.into_result(result?).map_err(|error| match error {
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
    if !is_playlist {
        for file in output.files.iter_mut().filter(|file| file.exists()) {
            *file = place.put(file, &options.folder, &options.url)?;
        }
    }
    output.saved().map(Some)
}

/// The name after the conversion that the arguments ask for.
fn converted(name: PathBuf, args: &[OsString]) -> PathBuf {
    let has = |option: &str| args.iter().any(|arg| arg == option);
    match (has("-x"), has("--remux-video")) {
        (true, _) => name.with_extension("mp3"),
        (_, true) => name.with_extension("mkv"),
        _ => name,
    }
}

fn arguments(
    tools: &Tools,
    options: &SaveOptions,
    unfinished: &str,
    is_playlist: bool,
) -> Result<Vec<OsString>, AppError> {
    let mut folder = options.folder.to_string_lossy().into_owned();
    if cfg!(windows) {
        // yt-dlp replaces `%NAME%` and `$NAME` there.
        folder = folder.replace('%', "%%").replace('$', "$$");
    }
    let mut args = Vec::new();
    if is_playlist {
        // yt-dlp skips the videos that are there. `-w` is for one that comes
        // while this one is downloaded.
        add(&mut args, &["-P", &format!("home:{folder}")]);
        add(&mut args, &["-P", &format!("temp:{unfinished}"), "-w"]);
    } else {
        // Not to its final place: see `Place::put`.
        add(&mut args, &["-P", &format!("home:{folder}/{unfinished}")]);
    }
    // A version that was chosen has a name of its own. Else 360p after 720p
    // finds the file of 720p, and keeps it.
    let version = match options.pick {
        Pick::Usual { .. } => "",
        Pick::Chosen { .. } => "%(height& {}p|)s%(language& {}|)s",
    };
    // Some sites have a whole text as the title. A name has at most 255 bytes.
    let name = format!("%(title).180B{version}.%(ext)s");
    add(&mut args, &["-o", &name]);

    let format = match options.container {
        Container::Mp4 => "mp4",
        Container::Mkv => "mkv",
        Container::Mp3 => "mp3",
    };
    match &options.pick {
        Pick::Usual { max_height } => {
            ytdlp::add_usual_format(&mut args, tools, format, *max_height);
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
                ytdlp::add_container(&mut args, tools, format);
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
    /// The name that the file will have, or `None` for a playlist.
    name: Option<Option<PathBuf>>,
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
                // A channel may not say how many it has.
                let keys = ["playlist_count", "playlist_index"];
                let is_single = keys.iter().all(|key| data[*key].is_null());
                let name = Path::new(data["filename"].as_str().unwrap_or_default()).file_name();
                self.name = if is_single {
                    name.map(|name| Some(name.into()))
                } else {
                    Some(None)
                };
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

    fn saved(mut self) -> Result<Saved, AppError> {
        // yt-dlp can name a file that it could not make. Of a playlist, one can
        // be moved away while the others are still coming.
        self.files.retain(|file| file.exists());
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
