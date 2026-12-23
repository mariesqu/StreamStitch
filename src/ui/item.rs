//! What a row of the list holds, and how it looks.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use slint::{Model, ModelRc, SharedString, VecModel};
use streamstitch::core::cache_scanner::CachePair;
use streamstitch::core::error::AppError;
use streamstitch::engine::{
    Container, JobEvent, LinkInfo, Pick, Place, SaveOptions, Saved, StreamKind,
};

use super::queue::{State, Target};
use super::words::{self, Usual};
use super::{Chip, Grid, Mark, Pair, Row, Thread, Tone};

const MAX_LOG_LINES: usize = 2000;

pub struct Item {
    pub open: bool,
    pub log_shown: bool,
    pub log: Log,
    pub work: Work,
    /// Why it failed.
    pub problem: Option<Problem>,
    pub saved: Option<Saved>,
    models: Models,
}

pub enum Work {
    Link(Box<Link>),
    Files(Files),
    Folder(Folder),
}

pub struct Problem {
    pub text: String,
    pub sign_in: bool,
    /// The system refused, most likely to write in the folder.
    folder: bool,
}

/// Kept from one look to the next, so that the controls on them stay.
#[derive(Default)]
struct Models {
    videos: Rc<VecModel<Chip>>,
    audios: Rc<VecModel<Chip>>,
    pairs: Rc<VecModel<Pair>>,
}

impl Target for Item {
    fn clashes(&self, other: &Self) -> bool {
        match (&self.work, &other.work) {
            (Work::Files(a), Work::Files(b)) => a.output == b.output,
            (Work::Folder(a), Work::Folder(b)) => a.output == b.output,
            _ => false,
        }
    }
}

impl Item {
    pub fn new(work: Work, open: bool) -> Self {
        Self {
            open,
            log_shown: false,
            log: Log::default(),
            work,
            problem: None,
            saved: None,
            models: Models::default(),
        }
    }

    /// Forgets how the last try went, and nothing that was chosen.
    pub fn start_over(&mut self) {
        self.problem = None;
        self.saved = None;
        match &mut self.work {
            Work::Link(link) => link.progress = Progress::default(),
            Work::Files(_) => {}
            // Those that are joined stay as they are.
            Work::Folder(folder) => {
                for pair in &mut folder.pairs {
                    if !matches!(pair.state, PairState::Done(_)) {
                        pair.state = PairState::Waiting;
                    }
                }
            }
        }
    }

    pub fn fail(&mut self, error: &AppError) {
        self.open = true;
        self.problem = Some(Problem {
            text: words::problem(error),
            sign_in: matches!(error, AppError::SignInNeeded),
            folder: matches!(error, AppError::Io(_)),
        });
        if let (Work::Link(link), AppError::SignInNeeded) = (&mut self.work, error) {
            link.asks_browser = true;
            link.asked_browser = link.asked_browser.or(Some(0));
        }
    }

    pub fn read(&mut self, event: JobEvent) {
        match (event, &mut self.work) {
            (JobEvent::Log(line), _) => self.log.add(line),
            (event, Work::Link(link)) => link.read(event),
            (event, Work::Folder(folder)) => folder.read(event),
            (_, Work::Files(_)) => {}
        }
    }

    /// The file or folder to show for a row that is done.
    pub fn result(&self) -> Option<&Path> {
        match &self.work {
            Work::Folder(folder) => Some(&folder.output),
            _ => self.saved.as_ref().map(|saved| saved.path.as_path()),
        }
    }

    pub fn look(&mut self, id: i32, state: State) -> Row {
        let (mark, tone) = self.mark(state);
        let mut row = Row {
            id,
            mark,
            tone,
            open: self.open,
            action: match state {
                State::Running => "Stop",
                State::LookingUp if matches!(self.work, Work::Link(_)) => "Stop",
                State::Done if matches!(self.work, Work::Folder(_)) => "Show folder",
                State::Done => "Show file",
                _ => "Remove",
            }
            .into(),
            browser: -1,
            videos: ModelRc::from(Rc::clone(&self.models.videos)),
            audios: ModelRc::from(Rc::clone(&self.models.audios)),
            pairs: ModelRc::from(Rc::clone(&self.models.pairs)),
            can_remove: state == State::Done,
            ..Row::default()
        };

        match state {
            State::Failed => row.side = "Not saved".into(),
            State::Stopped => row.side = "Stopped".into(),
            State::Waiting => row.side = "Waiting".into(),
            State::LookingUp | State::ToChoose | State::Running | State::Done => {}
        }
        if matches!(state, State::Failed | State::Stopped) {
            row.primary = "Try again".into();
            row.primary_on = true;
        }
        if let Some(problem) = &self.problem {
            row.message = problem.text.as_str().into();
        }
        if let Some(saved) = &self.saved {
            row.side = side_of(saved).into();
            row.message = told(saved).into();
            row.show_file = "Show file".into();
        }

        match &self.work {
            Work::Link(link) => {
                link.look(&mut row, state, self.problem.as_ref(), &self.models);
                // Some sites have a single file in a format of their own.
                let saved = self.saved.as_ref().filter(|saved| saved.files == 1);
                let real = saved.and_then(|saved| saved.path.extension());
                if let (Some(real), Some((start, _))) = (real, row.note.rsplit_once(", ")) {
                    let real = real.to_string_lossy().to_uppercase();
                    row.note = format!("{start}, {real}").into();
                }
            }
            Work::Files(files) => files.look(&mut row, state),
            Work::Folder(folder) => folder.look(&mut row, state, &self.models),
        }

        if !self.log.is_empty() {
            let label = if self.log_shown {
                "Hide log"
            } else {
                "Show log"
            };
            row.log_button = label.into();
        }
        if self.log_shown && self.open {
            row.log_shown = true;
            row.log = self.log.text();
        }
        row
    }

    fn mark(&self, state: State) -> (Mark, Tone) {
        match (state, &self.work) {
            (State::Waiting, _) => (Mark::Clock, Tone::Quiet),
            (State::Done, _) => (Mark::Done, Tone::Good),
            (State::Failed, _) => (Mark::Warning, Tone::Bad),
            (State::Stopped, _) => (Mark::Stopped, Tone::Quiet),
            (State::Running, Work::Link(_)) => (Mark::Download, Tone::Plain),
            (_, Work::Link(_)) => (Mark::Clock, Tone::Quiet),
            (_, Work::Files(_)) => (Mark::Join, Tone::Plain),
            (_, Work::Folder(_)) => (Mark::Folder, Tone::Plain),
        }
    }
}

fn side_of(saved: &Saved) -> String {
    if saved.already_there {
        let folder = saved.path.parent().unwrap_or(&saved.path);
        return format!("Already in {}", words::name(folder));
    }
    let size = words::size(saved.size);
    if saved.files > 1 {
        format!("{} files, {size}", saved.files)
    } else if saved.repaired {
        format!("{size}, header repaired")
    } else {
        size
    }
}

fn told(saved: &Saved) -> String {
    let path = saved.path.display();
    let size = words::size(saved.size);
    if saved.already_there && saved.files == 1 {
        // By its name: it can be another video.
        format!("Nothing was downloaded: this file was there before. {path}, {size}")
    } else if saved.files > 1 {
        format!("{} files, {size}. The last one is {path}", saved.files)
    } else {
        format!("{path}, {size}")
    }
}

// ── A link ──────────────────────────────────────────────────────────────────

pub struct Link {
    pub url: String,
    pub folder: PathBuf,
    pub usual: &'static Usual,
    /// "Choose…" was pressed, not "Save".
    pub choose: bool,
    /// Index in `words::BROWSERS` of the one to sign in with.
    pub browser: Option<usize>,
    /// A row that failed asks for the browser: one was used, or is needed.
    asks_browser: bool,
    /// The one it shows. `None` is no browser.
    pub asked_browser: Option<usize>,
    /// Keeps its files apart from those of the other rows.
    pub place: Place,
    /// What the site offers, once it was looked up.
    pub info: Option<LinkInfo>,
    title: Option<String>,
    /// Indexes in `info`.
    video: Option<usize>,
    audio: Option<usize>,
    progress: Progress,
}

/// Of the last try.
#[derive(Default)]
struct Progress {
    height: Option<u32>,
    language: Option<String>,
    video: Option<Stream>,
    audio: Option<Stream>,
    both: Option<Stream>,
    joining: bool,
}

#[derive(Clone, Copy)]
struct Stream {
    received: u64,
    total: Option<u64>,
    eta: Option<u64>,
    done: bool,
}

impl Link {
    pub fn new(
        url: &str,
        folder: PathBuf,
        usual: &'static Usual,
        browser: Option<usize>,
        choose: bool,
        place: Place,
    ) -> Self {
        Self {
            url: url.into(),
            folder,
            usual,
            choose,
            browser,
            asks_browser: browser.is_some(),
            asked_browser: browser,
            place,
            info: None,
            title: None,
            video: None,
            audio: None,
            progress: Progress::default(),
        }
    }

    pub fn cookie_browser(&self) -> Option<String> {
        Some(words::BROWSERS[self.browser?].to_lowercase())
    }

    /// Chooses what is nearest to the usual quality.
    pub fn offer(&mut self, info: LinkInfo) {
        self.title = Some(info.title.clone());
        self.audio = (!info.audios.is_empty()).then_some(0);
        self.video = None;
        if self.usual.container != Container::Mp3 || self.audio.is_none() {
            let limit = self.usual.max_height.unwrap_or(u32::MAX);
            let height = |i: &usize| info.videos[*i].height.unwrap_or(0);
            let all = || 0..info.videos.len();
            self.video = all()
                .filter(|i| height(i) <= limit)
                .max_by_key(height)
                .or_else(|| all().min_by_key(height));
        }
        self.info = Some(info);
    }

    /// The index after the last video stands for "None".
    pub fn choose_video(&mut self, index: usize) {
        let Some(info) = &self.info else { return };
        if index < info.videos.len() {
            self.video = Some(index);
        } else if self.can_drop_video() {
            self.video = None;
            self.audio = self.audio.or(Some(0));
        }
    }

    /// The index after the last track stands for "None".
    pub fn choose_audio(&mut self, index: usize) {
        let Some(info) = &self.info else { return };
        if index < info.audios.len() {
            self.audio = Some(index);
        } else if self.video.is_some() {
            self.audio = None;
        }
    }

    fn can_drop_video(&self) -> bool {
        let has_audios = self.info.as_ref().is_some_and(|i| !i.audios.is_empty());
        has_audios && (self.audio.is_some() || self.video_has_audio())
    }

    fn video_has_audio(&self) -> bool {
        let chosen = self.info.as_ref().zip(self.video);
        chosen.is_some_and(|(info, i)| info.videos[i].has_audio)
    }

    /// The track to save next to the video, unless that has its own sound.
    fn chosen_audio(&self) -> Option<usize> {
        self.audio.filter(|_| !self.video_has_audio())
    }

    fn container(&self) -> Container {
        match (&self.info, self.video, self.usual.container) {
            (None, _, usual) => usual,
            (Some(_), None, _) => Container::Mp3,
            (Some(_), Some(_), Container::Mp3) => Container::Mp4,
            (Some(_), Some(_), usual) => usual,
        }
    }

    pub fn options(&self) -> SaveOptions {
        let pick = match &self.info {
            None => Pick::Usual {
                max_height: self.usual.max_height,
            },
            Some(info) => Pick::Chosen {
                video: self.video.map(|i| info.videos[i].id.clone()),
                audio: self.chosen_audio().map(|i| info.audios[i].id.clone()),
            },
        };
        SaveOptions {
            url: self.url.clone(),
            folder: self.folder.clone(),
            container: self.container(),
            pick,
            cookie_browser: self.cookie_browser(),
        }
    }

    fn read(&mut self, event: JobEvent) {
        let progress = &mut self.progress;
        match event {
            JobEvent::Title {
                title,
                height,
                language,
            } => {
                self.title = Some(title);
                // A playlist has one after the other.
                *progress = Progress {
                    height,
                    language,
                    ..Progress::default()
                };
            }
            JobEvent::Stream {
                kind,
                received,
                total,
                eta,
                done,
            } => {
                let stream = match kind {
                    StreamKind::Video => &mut progress.video,
                    StreamKind::Audio => &mut progress.audio,
                    StreamKind::Both => &mut progress.both,
                };
                *stream = Some(Stream {
                    received,
                    total: total.filter(|total| *total > 0),
                    eta,
                    done,
                });
            }
            JobEvent::Joining => progress.joining = true,
            _ => {}
        }
    }

    /// Such as "1080p, English audio, MP4".
    fn quality(&self) -> String {
        let container = self.container();
        if container == Container::Mp3 {
            return "Audio, MP3".into();
        }
        let (mut height, mut language) = (self.progress.height, self.progress.language.as_deref());
        if let Some(info) = &self.info {
            height = height.or(self.video.and_then(|i| info.videos[i].height));
            let audio = self.chosen_audio();
            language = audio.and_then(|i| info.audios[i].language.as_deref());
        }
        let Some(height) = height else {
            return self.usual.label.into();
        };
        let language = language.map(|code| format!("{} audio, ", words::language(code)));
        format!(
            "{height}p, {}{}",
            language.unwrap_or_default(),
            words::container_name(container)
        )
    }

    fn look(&self, row: &mut Row, state: State, problem: Option<&Problem>, models: &Models) {
        row.title = self.title.as_deref().unwrap_or(&self.url).into();
        row.note = self.quality().into();
        match state {
            State::LookingUp => row.note = "Looking up…".into(),
            State::ToChoose => self.look_choose(row, models),
            State::Waiting | State::Running => self.look_threads(row, state == State::Running),
            State::Failed => {
                row.can_update = true;
                let folder = problem.is_some_and(|problem| problem.folder);
                // The browser may be what is wrong, such as one that is not
                // installed.
                if !folder && self.asks_browser {
                    row.browser = self.asked_browser.map_or(0, |index| index as i32 + 1);
                } else {
                    row.place = place(&self.folder);
                }
                if let Some(problem) = problem.filter(|problem| problem.sign_in) {
                    row.note = problem.text.as_str().into();
                    row.message =
                        "Use the sign-in from a browser where you can already watch it.".into();
                }
            }
            State::Stopped => row.place = place(&self.folder),
            State::Done => {}
        }
    }

    fn look_choose(&self, row: &mut Row, models: &Models) {
        let Some(info) = &self.info else { return };
        row.note = match info.duration {
            Some(seconds) => words::time(seconds.round() as u64).into(),
            None => "Length not known".into(),
        };
        row.side = "Ready when you are".into();
        row.grid = Grid::Choose;
        row.video.shown = !info.videos.is_empty();
        row.audio.shown = !info.audios.is_empty() && !self.video_has_audio();

        let size_text = |size: Option<u64>| size.map(words::size).unwrap_or_default().into();
        let none = |on, enabled| Chip {
            label: "None".into(),
            size: "".into(),
            on,
            enabled,
        };
        let videos = info.videos.iter().enumerate().map(|(i, video)| Chip {
            label: match video.height {
                Some(height) => format!("{height}p").into(),
                None => "Video".into(),
            },
            size: size_text(video.size),
            on: self.video == Some(i),
            enabled: true,
        });
        // Without a separate sound there is nothing else to save.
        let no_video = none(self.video.is_none(), self.can_drop_video());
        let no_video = (!info.audios.is_empty()).then_some(no_video);
        sync(&models.videos, videos.chain(no_video).collect());

        let audios = info.audios.iter().enumerate().map(|(i, audio)| Chip {
            label: match &audio.language {
                Some(code) => words::language(code).into(),
                None if info.audios.len() == 1 => "Original".into(),
                None => format!("Track {}", i + 1).into(),
            },
            size: size_text(audio.size),
            on: self.audio == Some(i),
            enabled: true,
        });
        let no_audio = none(self.audio.is_none(), self.video.is_some());
        sync(&models.audios, audios.chain([no_audio]).collect());

        let container = self.container();
        let is_mp3 = container == Container::Mp3;
        row.out = self.chosen_name(info).into();
        row.out_ready = true;
        let video = self.video.map(|i| info.videos[i].size);
        let audio = self.chosen_audio().map(|i| info.audios[i].size);
        row.out_size = match (video, audio) {
            (Some(Some(video)), Some(Some(audio))) => {
                format!("about {}", words::size(video + audio)).into()
            }
            (Some(Some(video)), None) => words::size(video).into(),
            // An MP3 is not as large as what it is made from.
            (None, Some(Some(audio))) => format!("about {}", words::size(audio)).into(),
            _ => "".into(),
        };
        row.primary = if is_mp3 { "Save audio" } else { "Save video" }.into();
        row.primary_on = true;
        row.place = place(&self.folder);
    }

    /// As the engine names it, so that two qualities are two files.
    fn chosen_name(&self, info: &LinkInfo) -> String {
        let mut name = info.title.clone();
        if let Some(height) = self.video.and_then(|i| info.videos[i].height) {
            name += &format!(" {height}p");
        }
        let audio = self.chosen_audio();
        if let Some(language) = audio.and_then(|i| info.audios[i].language.as_deref()) {
            name += &format!(" {language}");
        }
        // A single file stays what it is.
        let alone = self.video.filter(|_| audio.is_none());
        let extension = alone.and_then(|i| info.videos[i].extension.clone());
        let container = || words::container_name(self.container()).to_lowercase();
        format!("{name}.{}", extension.unwrap_or_else(container))
    }

    fn look_threads(&self, row: &mut Row, running: bool) {
        let progress = &self.progress;
        let is_mp3 = self.container() == Container::Mp3;
        // One file that has the two is one thread.
        let single = progress.both.is_some() || self.video_has_audio();
        let has_video = single || !is_mp3;
        let has_audio = !single && (self.info.is_none() || self.chosen_audio().is_some());
        let video = progress.both.or(progress.video).filter(|_| has_video);
        let audio = progress.audio.filter(|_| has_audio);

        row.grid = Grid::Threads;
        if has_video {
            row.video = thread(video);
        }
        if has_audio {
            row.audio = thread(audio);
        }
        row.out_ready = progress.joining;
        row.out = match (progress.joining, is_mp3) {
            (true, true) => "Turning it into an MP3".into(),
            (true, false) => "Joining the two into one file".into(),
            (false, true) => "Turned into an MP3 when it is here".into(),
            (false, false) if has_video && has_audio => "Joined when both are here".into(),
            (false, false) => format!("Goes to {}", words::name(&self.folder)).into(),
        };
        if !running {
            return;
        }

        row.line = !row.open;
        let spoken_video = has_video.then(|| spoken("Video", video));
        let spoken_audio = has_audio.then(|| spoken("audio", audio));
        let both: Vec<_> = spoken_video.into_iter().chain(spoken_audio).collect();
        row.line_label = both.join(", ").into();

        let current = [video, audio].into_iter().flatten().find(|s| !s.done);
        row.side = match current {
            _ if progress.joining && is_mp3 => "Converting".into(),
            _ if progress.joining => "Joining".into(),
            None if video.is_none() && audio.is_none() => "Starting".into(),
            None => "Downloading".into(),
            Some(stream) => match (row.open, stream.eta, stream.total) {
                (true, Some(eta), _) => format!("{} left", words::time(eta)).into(),
                (true, None, _) => "Downloading".into(),
                (false, _, Some(total)) => words::size_of(stream.received, total).into(),
                (false, _, None) => words::size(stream.received).into(),
            },
        };
    }
}

fn place(folder: &Path) -> SharedString {
    format!("in {}", words::name(folder)).into()
}

fn thread(stream: Option<Stream>) -> Thread {
    let (text, end, filled) = match stream {
        None => ("Not started".into(), "".into(), 0.0),
        Some(stream) if stream.done => (words::size(stream.received), "Downloaded".into(), 1.0),
        Some(stream) => match stream.total {
            Some(total) => {
                let percent = percent(stream.received, total);
                let text = words::size_of(stream.received, total);
                (text, format!("{percent}%"), percent as f32 / 100.0)
            }
            None => (words::size(stream.received), "Size not known".into(), -1.0),
        },
    };
    Thread {
        shown: true,
        text: text.into(),
        end: end.into(),
        filled,
        picked: false,
    }
}

/// 100 is for what is done.
fn percent(received: u64, total: u64) -> u64 {
    (received.saturating_mul(100) / total).min(99)
}

fn spoken(name: &str, stream: Option<Stream>) -> String {
    match stream {
        None => format!("{name} not started"),
        Some(stream) if stream.done => format!("{name} downloaded"),
        Some(stream) => match stream.total {
            Some(total) => format!("{name} {}%", percent(stream.received, total)),
            None => format!("{name} {}", words::size(stream.received)),
        },
    }
}

// ── Two files ───────────────────────────────────────────────────────────────

#[derive(Default)]
pub struct Files {
    video: Option<PathBuf>,
    audio: Option<PathBuf>,
    output: Option<PathBuf>,
    /// The output was picked, not suggested.
    output_picked: bool,
    video_repair: bool,
    audio_repair: bool,
}

/// Video, audio and output.
type ThreePaths = (PathBuf, PathBuf, PathBuf);

impl Files {
    /// Suggests an output next to it, with a name that is not `taken`.
    pub fn set_video(&mut self, path: &Path, taken: impl Fn(&Path) -> bool) {
        self.video = Some(path.to_path_buf());
        self.video_repair = false;
        if !self.output_picked {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            let name = |number| match number {
                1 => path.with_file_name(format!("{stem}_merged.mp4")),
                _ => path.with_file_name(format!("{stem}_merged ({number}).mp4")),
            };
            self.output = (1..).map(name).find(|output| !taken(output));
        }
    }

    pub fn set_audio(&mut self, path: &Path) {
        self.audio = Some(path.to_path_buf());
        self.audio_repair = false;
    }

    pub fn set_output(&mut self, path: &Path) {
        self.output = Some(path.to_path_buf());
        self.output_picked = true;
    }

    pub fn output(&self) -> Option<&Path> {
        self.output.as_deref()
    }

    /// The header of this file has padding.
    pub fn needs_repair(&mut self, path: &Path) {
        self.video_repair |= self.video.as_deref() == Some(path);
        self.audio_repair |= self.audio.as_deref() == Some(path);
    }

    /// The paths, or what is missing.
    pub fn ready(&self) -> Result<ThreePaths, &'static str> {
        match (&self.video, &self.audio, &self.output) {
            (Some(video), Some(audio), Some(output)) => {
                Ok((video.clone(), audio.clone(), output.clone()))
            }
            (None, None, _) => Err("Choose a video and an audio file first"),
            (None, ..) => Err("Choose a video file first"),
            _ => Err("Choose an audio file first"),
        }
    }

    fn look(&self, row: &mut Row, state: State) {
        let stem = |path: &Path| {
            let stem = path.file_stem().unwrap_or(path.as_os_str());
            stem.to_string_lossy().into_owned()
        };
        row.title = match (&self.video, &self.audio) {
            (Some(video), Some(audio)) if state != State::ToChoose => {
                format!("{} + {}", stem(video), stem(audio)).into()
            }
            _ => "Join two files".into(),
        };
        if state == State::Done {
            row.note = "Joined from two files".into();
            return;
        }
        row.note = "Nothing is re-encoded, so it takes seconds".into();

        row.grid = Grid::Files;
        row.editable = !matches!(state, State::Waiting | State::Running);
        row.video = file(
            self.video.as_deref(),
            self.video_repair,
            "No video file yet",
        );
        row.audio = file(
            self.audio.as_deref(),
            self.audio_repair,
            "No audio file yet",
        );
        row.out_ready = self.output.is_some();
        row.out = match &self.output {
            None => "Goes next to the video".into(),
            Some(output) => {
                let folder = output.parent();
                let name = words::name(output);
                if folder == self.video.as_deref().and_then(Path::parent) {
                    format!("{name}, next to the video").into()
                } else {
                    let folder = words::name(folder.unwrap_or(output));
                    format!("{name}, in {folder}").into()
                }
            }
        };
        match state {
            State::ToChoose => {
                row.primary = "Join files".into();
                match self.ready() {
                    Ok(_) => row.primary_on = true,
                    Err(reason) => row.reason = reason.into(),
                }
            }
            State::Running => row.side = "Joining".into(),
            State::Failed => row.side = "Not joined".into(),
            _ => {}
        }
    }
}

fn file(path: Option<&Path>, repair: bool, missing: &str) -> Thread {
    let text = match path {
        None => missing.into(),
        Some(path) if repair => {
            format!("{}, header will be repaired in a copy", words::name(path))
        }
        Some(path) => words::name(path),
    };
    Thread {
        shown: true,
        text: text.into(),
        picked: path.is_some(),
        ..Thread::default()
    }
}

// ── A bilibili folder ───────────────────────────────────────────────────────

pub struct Folder {
    pub path: PathBuf,
    pub output: PathBuf,
    pairs: Vec<PairItem>,
    /// Indexes of those that are joined in this try.
    batch: Vec<usize>,
}

struct PairItem {
    files: CachePair,
    state: PairState,
}

enum PairState {
    Waiting,
    Joining,
    Done(Saved),
    Failed(String),
}

impl Folder {
    pub fn new(path: PathBuf) -> Self {
        Self {
            output: path.join("merged_output"),
            path,
            pairs: Vec::new(),
            batch: Vec::new(),
        }
    }

    pub fn set_pairs(&mut self, pairs: Vec<CachePair>) {
        let waiting = |files| PairItem {
            files,
            state: PairState::Waiting,
        };
        self.pairs = pairs.into_iter().map(waiting).collect();
    }

    pub fn count(&self) -> usize {
        self.pairs.len()
    }

    /// Those that are not joined yet.
    pub fn next_batch(&mut self) -> Vec<CachePair> {
        let is_joined = |i: &usize| matches!(self.pairs[*i].state, PairState::Done(_));
        self.batch = (0..self.pairs.len()).filter(|i| !is_joined(i)).collect();
        let files = |i: &usize| self.pairs[*i].files.clone();
        self.batch.iter().map(files).collect()
    }

    /// The file of a pair that was joined.
    pub fn saved(&self, index: usize) -> Option<&Path> {
        match &self.pairs.get(index)?.state {
            PairState::Done(saved) => Some(&saved.path),
            _ => None,
        }
    }

    fn read(&mut self, event: JobEvent) {
        let (index, state) = match event {
            JobEvent::PairStarted { index } => (index, PairState::Joining),
            JobEvent::PairFinished { index, result } => (
                index,
                match result {
                    Ok(saved) => PairState::Done(saved),
                    Err(reason) => PairState::Failed(reason),
                },
            ),
            _ => return,
        };
        let pair = self.batch.get(index).and_then(|i| self.pairs.get_mut(*i));
        if let Some(pair) = pair {
            pair.state = state;
        }
    }

    fn look(&self, row: &mut Row, state: State, models: &Models) {
        // A folder is often called "download", so its parent says more.
        let parent = self.path.parent().and_then(Path::file_name);
        let name = words::name(&self.path);
        row.title = match parent {
            Some(parent) => format!("{}/{name}", parent.to_string_lossy()).into(),
            None => name.into(),
        };
        let place = if self.output == self.path.join("merged_output") {
            "merged_output, next to the originals".into()
        } else {
            self.output.display().to_string()
        };
        let verb = if state == State::Done {
            "Saved"
        } else {
            "Saves"
        };
        row.note = format!("{verb} in {place}").into();

        let count = self.pairs.len();
        let is_joined = |pair: &&PairItem| matches!(pair.state, PairState::Done(_));
        let joined = self.pairs.iter().filter(is_joined).count();
        if matches!(state, State::Running | State::Failed | State::Stopped) && count > 0 {
            row.side = format!("{joined} of {count} joined").into();
        }
        if matches!(state, State::ToChoose | State::Failed | State::Stopped) && count > 0 {
            row.place = format!("in {}", words::name(&self.output)).into();
        }
        match state {
            State::LookingUp => row.note = "Looking for videos…".into(),
            State::ToChoose => {
                row.side = videos(count).into();
                row.primary = format!("Join {}", videos(count)).into();
                row.primary_on = true;
            }
            State::Done => {
                row.side = format!("{} joined", videos(count)).into();
                row.message = self.output.display().to_string().into();
                row.show_file = "Show folder".into();
            }
            State::Failed if count == 0 => row.side = "Nothing to join".into(),
            _ => {}
        }

        let active = matches!(state, State::Running | State::Waiting);
        let pairs = self.pairs.iter().map(|pair| pair.look(active)).collect();
        sync(&models.pairs, pairs);
    }
}

fn videos(count: usize) -> String {
    format!("{count} video{}", if count == 1 { "" } else { "s" })
}

impl PairItem {
    fn look(&self, active: bool) -> Pair {
        let (mark, tone, side) = match &self.state {
            PairState::Joining if active => (Mark::Join, Tone::Plain, "Joining".into()),
            PairState::Waiting if active => (Mark::Clock, Tone::Quiet, "Waiting".into()),
            PairState::Joining | PairState::Waiting => (Mark::Join, Tone::Quiet, String::new()),
            PairState::Done(saved) => (Mark::Done, Tone::Good, side_of(saved)),
            PairState::Failed(_) => (Mark::Warning, Tone::Bad, "Not joined".into()),
        };
        Pair {
            mark,
            tone,
            title: self.files.title.as_str().into(),
            note: match &self.state {
                PairState::Failed(reason) => reason.as_str().into(),
                _ => "".into(),
            },
            side: side.into(),
            saved: matches!(self.state, PairState::Done(_)),
        }
    }
}

/// Changes only what differs, so that the controls on the model stay.
fn sync<T: Clone + PartialEq + 'static>(model: &VecModel<T>, new: Vec<T>) {
    if model.row_count() != new.len() {
        return model.set_vec(new);
    }
    for (i, new) in new.into_iter().enumerate() {
        if model.row_data(i).as_ref() != Some(&new) {
            model.set_row_data(i, new);
        }
    }
}

// ── The log ─────────────────────────────────────────────────────────────────

#[derive(Default)]
pub struct Log {
    lines: VecDeque<String>,
    /// All lines in one, until a new one comes.
    text: Option<SharedString>,
}

impl Log {
    pub fn add(&mut self, line: String) {
        if self.lines.len() == MAX_LOG_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
        self.text = None;
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn text(&mut self) -> SharedString {
        let lines = self.lines.make_contiguous();
        let text = self.text.get_or_insert_with(|| lines.join("\n").into());
        text.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use streamstitch::engine::{AudioChoice, VideoChoice};

    fn video(height: u32, mb: Option<u64>, has_audio: bool) -> VideoChoice {
        VideoChoice {
            id: format!("v{height}"),
            height: Some(height),
            size: mb.map(|mb| mb << 20),
            has_audio,
            extension: None,
        }
    }

    fn audio(language: &str, mb: Option<u64>) -> AudioChoice {
        AudioChoice {
            id: format!("a-{language}"),
            language: Some(language.into()),
            size: mb.map(|mb| mb << 20),
        }
    }

    fn info(videos: Vec<VideoChoice>, audios: Vec<AudioChoice>) -> LinkInfo {
        LinkInfo {
            title: "Lighthouse".into(),
            duration: Some(760.0),
            videos,
            audios,
        }
    }

    fn new_link(key: &str) -> Link {
        let usual = words::USUALS.iter().find(|usual| usual.key == key).unwrap();
        Link::new(
            "https://a/1",
            "/x/Downloads".into(),
            usual,
            None,
            false,
            Place::default(),
        )
    }

    fn usual_item(key: &str, open: bool) -> Item {
        Item::new(Work::Link(Box::new(new_link(key))), open)
    }

    fn offered(key: &str, info: LinkInfo) -> Item {
        let mut link = new_link(key);
        link.offer(info);
        Item::new(Work::Link(Box::new(link)), true)
    }

    fn link(item: &mut Item) -> &mut Link {
        match &mut item.work {
            Work::Link(link) => link,
            _ => unreachable!(),
        }
    }

    fn two_and_two() -> LinkInfo {
        info(
            vec![
                video(2160, Some(1434), false),
                video(1080, Some(118), false),
                video(720, None, false),
            ],
            vec![audio("en", Some(11)), audio("es", Some(12))],
        )
    }

    #[test]
    fn the_nearest_quality_is_chosen_first() {
        for (key, expected) in [
            ("best-mp4", Some(0)),
            ("1080-mkv", Some(1)),
            ("720-mp4", Some(2)),
            ("480-mp4", Some(2)),
            ("mp3", None),
        ] {
            let mut item = offered(key, two_and_two());
            assert_eq!(link(&mut item).video, expected, "{key}");
            assert_eq!(link(&mut item).audio, Some(0));
        }
    }

    #[test]
    fn the_choice_says_what_will_be_saved() {
        let mut item = offered("1080-mp4", two_and_two());
        let row = item.look(1, State::ToChoose);
        assert_eq!(row.title, "Lighthouse");
        assert_eq!(row.note, "12 min 40 s");
        assert_eq!(row.out, "Lighthouse 1080p en.mp4");
        assert_eq!(row.out_size, "about 129 MB");
        assert_eq!(row.primary, "Save video");
        assert_eq!(row.place, "in Downloads");
        let chips: Vec<_> = row.videos.iter().collect();
        let labels: Vec<_> = chips.iter().map(|chip| chip.label.as_str()).collect();
        assert_eq!(labels, ["2160p", "1080p", "720p", "None"]);
        assert_eq!(chips[0].size, "1.4 GB");
        assert_eq!(chips[2].size, "");
        assert!(chips[1].on && !chips[0].on);

        // An unknown size makes the sum unknown.
        link(&mut item).choose_video(2);
        assert_eq!(item.look(1, State::ToChoose).out_size, "");
        // The video alone.
        link(&mut item).choose_video(1);
        link(&mut item).choose_audio(2);
        let row = item.look(1, State::ToChoose);
        assert_eq!(row.out_size, "118 MB");
        assert_eq!(row.out, "Lighthouse 1080p.mp4");
        let expected = Pick::Chosen {
            video: Some("v1080".into()),
            audio: None,
        };
        assert_eq!(link(&mut item).options().pick, expected);
    }

    #[test]
    fn none_is_never_chosen_for_both() {
        let mut item = offered("best-mp4", two_and_two());
        link(&mut item).choose_video(3);
        let row = item.look(1, State::ToChoose);
        assert_eq!(row.primary, "Save audio");
        assert_eq!(row.out, "Lighthouse en.mp3");
        assert_eq!(row.out_size, "about 11 MB");
        assert!(!row.audios.row_data(2).unwrap().enabled);
        link(&mut item).choose_audio(2);
        assert_eq!(link(&mut item).audio, Some(0));
        assert_eq!(link(&mut item).options().container, Container::Mp3);

        link(&mut item).choose_video(0);
        link(&mut item).choose_audio(2);
        let row = item.look(1, State::ToChoose);
        assert!(!row.videos.row_data(3).unwrap().enabled);
        link(&mut item).choose_video(3);
        assert_eq!(link(&mut item).video, Some(0));
    }

    #[test]
    fn a_video_with_sound_needs_no_audio() {
        let one = info(vec![video(720, Some(60), true)], vec![]);
        let mut item = offered("best-mkv", one);
        let row = item.look(1, State::ToChoose);
        assert!(row.video.shown && !row.audio.shown);
        assert_eq!(row.videos.row_count(), 1);
        assert_eq!(row.out_size, "60 MB");
        let row = item.look(1, State::Running);
        assert!(row.video.shown && !row.audio.shown);

        // Next to separate tracks, its own sound is used.
        let mixed = info(vec![video(720, Some(60), true)], vec![audio("en", None)]);
        let mut item = offered("best-mp4", mixed);
        let options = link(&mut item).options();
        assert!(matches!(options.pick, Pick::Chosen { audio: None, .. }));
    }

    fn stream(kind: StreamKind, received: u64, total: Option<u64>, done: bool) -> JobEvent {
        JobEvent::Stream {
            kind,
            received: received << 20,
            total: total.map(|mb| mb << 20),
            eta: (!done).then_some(4),
            done,
        }
    }

    #[test]
    fn a_running_row_shows_its_threads() {
        let mut item = usual_item("best-mp4", false);
        let row = item.look(1, State::Running);
        assert_eq!(row.title, "https://a/1");
        assert_eq!(row.note, "Best, MP4");
        assert_eq!(row.side, "Starting");

        item.read(JobEvent::Title {
            title: "Lighthouse".into(),
            height: Some(1080),
            language: Some("en".into()),
        });
        item.read(stream(StreamKind::Video, 73, Some(118), false));
        let row = item.look(1, State::Running);
        assert_eq!(row.title, "Lighthouse");
        assert_eq!(row.note, "1080p, English audio, MP4");
        assert_eq!(row.side, "73 of 118 MB");
        assert!(row.line);
        assert_eq!(row.line_label, "Video 61%, audio not started");
        item.open = true;
        let row = item.look(1, State::Running);
        assert!(!row.line);
        assert_eq!(row.side, "4 s left");
        assert_eq!(row.video.text, "73 of 118 MB");
        assert_eq!(row.video.end, "61%");
        assert_eq!(row.audio.text, "Not started");
        assert_eq!(row.out, "Joined when both are here");

        item.read(stream(StreamKind::Video, 118, Some(118), true));
        item.read(stream(StreamKind::Audio, 11, Some(11), true));
        item.read(JobEvent::Joining);
        let row = item.look(1, State::Running);
        assert_eq!(row.video.end, "Downloaded");
        assert_eq!((row.video.filled, row.audio.filled), (1.0, 1.0));
        assert_eq!(row.side, "Joining");
        assert!(row.out_ready);
    }

    #[test]
    fn an_unknown_total_is_neither_empty_nor_full() {
        let mut item = usual_item("best-mp4", true);
        item.read(stream(StreamKind::Both, 5, None, false));
        let row = item.look(1, State::Running);
        assert!(row.video.shown && !row.audio.shown, "one thread");
        assert!(row.video.filled < 0.0);
        assert_eq!(row.video.text, "5.0 MB");
        assert_eq!(row.video.end, "Size not known");
        // Nor is what is nearly there done.
        item.read(stream(StreamKind::Both, 118, Some(118), false));
        assert_eq!(item.look(1, State::Running).video.end, "99%");
    }

    #[test]
    fn an_mp3_has_an_audio_thread_only() {
        let mut item = usual_item("mp3", true);
        let row = item.look(1, State::Waiting);
        assert!(!row.video.shown && row.audio.shown);
        assert_eq!(row.note, "Audio, MP3");
    }

    #[test]
    fn a_file_that_was_there_is_not_called_saved() {
        let mut saved = Saved {
            path: "/x/Downloads/v.mp4".into(),
            size: 84 << 20,
            files: 1,
            already_there: true,
            repaired: false,
        };
        assert_eq!(side_of(&saved), "Already in Downloads");
        saved.already_there = false;
        assert_eq!(side_of(&saved), "84 MB");
        saved.repaired = true;
        assert_eq!(side_of(&saved), "84 MB, header repaired");
        saved.files = 3;
        assert_eq!(side_of(&saved), "3 files, 84 MB");
    }

    #[test]
    fn a_new_output_is_suggested_until_one_is_picked() {
        let mut files = Files::default();
        assert!(files.ready().is_err());
        files.set_video(Path::new("/videos/a.b.mkv"), |_| false);
        assert_eq!(files.output(), Some(Path::new("/videos/a.b_merged.mp4")));
        files.set_video(Path::new("/videos/c.mkv"), |_| false);
        assert_eq!(files.output(), Some(Path::new("/videos/c_merged.mp4")));
        files.set_output(Path::new("/x/mine.mp4"));
        files.set_video(Path::new("/videos/d.mkv"), |_| false);
        assert_eq!(files.output(), Some(Path::new("/x/mine.mp4")));
        assert_eq!(files.ready(), Err("Choose an audio file first"));
        files.set_audio(Path::new("/videos/d.m4a"));
        assert!(files.ready().is_ok());
    }

    #[test]
    fn the_log_keeps_the_last_lines() {
        let mut log = Log::default();
        assert!(log.is_empty());
        for i in 0..2005 {
            log.add(format!("line {i}"));
        }
        let text = log.text();
        assert_eq!(text.lines().count(), 2000);
        assert!(text.starts_with("line 5\n") && text.ends_with("line 2004"));
    }
}
