//! Runs what the buttons ask for on a worker thread and shows how it goes.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;

use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel, Weak};
use streamstitch::core::cache_scanner::{scan, CachePair};
use streamstitch::core::error::AppError;
use streamstitch::core::process::CancelToken;
use streamstitch::core::tools::Tools;
use streamstitch::core::version::Version;
use streamstitch::engine::{
    self, BatchResult, DownloadOptions, Event, MergeOptions, Update, UpdateOptions,
};

use super::{App, LineKind, LogLine, MainWindow, Tab};

/// From the worker thread to the UI thread.
enum Message {
    Engine(Event),
    Finished(Result<Done, AppError>),
    Scanned(PathBuf, Result<Vec<CachePair>, AppError>),
    /// The yt-dlp to use, found by the check at the start.
    Checked(PathBuf, Version),
}

enum Done {
    Download,
    Merge { size_mb: f64 },
    Batch(BatchResult),
    Update(Update),
}

struct Job {
    cancel: CancelToken,
    thread: JoinHandle<()>,
}

/// Sends messages, then wakes the UI thread to read them.
#[derive(Clone)]
struct Outbox {
    sender: Sender<Message>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Outbox {
    fn send(&self, message: Message) {
        // Fails only when the window is gone.
        let _ = self.sender.send(message);
        (self.wake)();
    }
}

pub struct Controller {
    window: Weak<MainWindow>,
    tools: RefCell<Tools>,
    /// `None` when there is no folder for them.
    updates: Option<UpdateOptions>,
    check: RefCell<Option<Job>>,
    log: Rc<VecModel<LogLine>>,
    pairs: RefCell<Vec<CachePair>>,
    job: RefCell<Option<Job>>,
    inbox: Receiver<Message>,
    outbox: Outbox,
}

impl Controller {
    /// `wake` is called from any thread and must make the UI thread call the
    /// window's `drain`.
    pub fn new(
        window: &MainWindow,
        tools: Tools,
        updates: Option<UpdateOptions>,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Rc<Self> {
        let (sender, inbox) = channel();
        let controller = Rc::new(Self {
            window: window.as_weak(),
            tools: RefCell::new(tools),
            updates,
            check: RefCell::default(),
            log: Rc::default(),
            pairs: RefCell::default(),
            job: RefCell::default(),
            inbox,
            outbox: Outbox {
                sender,
                wake: Arc::new(wake),
            },
        });

        let app = window.global::<App>();
        app.set_ytdlp_found(controller.tools.borrow().ytdlp.is_some());
        app.set_ffmpeg_found(controller.tools.borrow().ffmpeg.is_some());
        app.set_log(ModelRc::from(Rc::clone(&controller.log)));

        let on = |action: fn(&Self)| {
            let controller = Rc::downgrade(&controller);
            move || {
                if let Some(controller) = controller.upgrade() {
                    action(&controller);
                }
            }
        };
        app.on_start(on(Self::start));
        app.on_cancel(on(Self::cancel));
        app.on_scan(on(Self::scan));
        app.on_update_ytdlp(on(Self::update_ytdlp));
        app.on_paste_url(on(Self::paste_url));
        app.on_copy_log(on(Self::copy_log));
        app.on_drain(on(Self::drain));
        controller.check_ytdlp();
        controller
    }

    /// The video file dialog's answer. Suggests an output next to it.
    pub fn video_picked(&self, path: &Path) {
        self.with_app(|app| {
            app.set_video_path(text(path));
            if app.get_merge_output().is_empty() {
                let stem = path.file_stem().unwrap_or_default().to_string_lossy();
                app.set_merge_output(text(&path.with_file_name(format!("{stem}_merged.mp4"))));
            }
        });
    }

    /// Stop what is running, so that no child outlives the app.
    pub fn shut_down(&self) {
        let jobs = [self.job.take(), self.check.take()];
        for job in jobs.iter().flatten() {
            job.cancel.cancel();
        }
        for job in jobs.into_iter().flatten() {
            let _ = job.thread.join();
        }
    }

    /// Finds out which yt-dlp is the newest, while the app can be used: each
    /// one takes seconds to say its version.
    fn check_ytdlp(&self) {
        let Some(updates) = &self.updates else {
            return;
        };
        let cancel = CancelToken::default();
        let (tools, folder) = (self.tools.borrow().clone(), updates.folder.clone());
        let (token, outbox) = (cancel.clone(), self.outbox.clone());
        let thread = std::thread::spawn(move || {
            if let Ok(Some((ytdlp, version))) = tools.newest_ytdlp(&folder, &token) {
                outbox.send(Message::Checked(ytdlp, version));
            }
        });
        self.check.replace(Some(Job { cancel, thread }));
    }

    /// From the next job on.
    fn use_ytdlp(&self, app: &App, ytdlp: PathBuf, version: &Version) {
        self.tools.borrow_mut().ytdlp = Some(ytdlp);
        app.set_ytdlp_found(true);
        app.set_ytdlp_version(version.to_string().into());
    }

    fn start(&self) {
        self.with_app(|app| {
            if app.get_processing() || app.get_scanning() {
                return;
            }
            self.log.clear();
            match app.get_tab() {
                Tab::Download => self.start_download(app),
                Tab::Merge => self.start_merge(app),
                Tab::Batch => self.start_batch(app),
            }
        });
    }

    fn start_download(&self, app: &App) {
        let url = trimmed(app.get_url());
        let output_dir = trimmed(app.get_download_folder());
        if url.is_empty() {
            return self.add_line("Error: Please paste a video URL.");
        }
        if output_dir.is_empty() {
            return self.add_line("Error: Please select an output folder.");
        }
        let options = DownloadOptions {
            url,
            output_dir,
            quality: app.get_quality().into(),
            format: app.get_format().into(),
            cookie_browser: app.get_use_cookies().then(|| app.get_browser().into()),
        };
        self.run(app, "Downloading...", move |tools, cancel, emit| {
            engine::download(tools, &options, cancel, emit).map(|()| Done::Download)
        });
    }

    fn start_merge(&self, app: &App) {
        let video = trimmed(app.get_video_path());
        let audio = trimmed(app.get_audio_path());
        let output = trimmed(app.get_merge_output());
        if video.is_empty() || audio.is_empty() || output.is_empty() {
            return self.add_line("Error: Please select video, audio, and output files.");
        }
        let options = MergeOptions {
            video_path: video.into(),
            audio_path: audio.into(),
            output_path: output.into(),
            fix_headers: app.get_fix_headers(),
        };
        self.run(app, "Merging...", move |tools, cancel, emit| {
            engine::merge(tools, &options, cancel, emit).map(|size_mb| Done::Merge { size_mb })
        });
    }

    fn start_batch(&self, app: &App) {
        let pairs = self.pairs.borrow().clone();
        let output = PathBuf::from(trimmed(app.get_batch_output()));
        if pairs.is_empty() {
            return self.add_line("Error: Scan a folder first.");
        }
        if output.as_os_str().is_empty() {
            return self.add_line("Error: Select an output folder.");
        }
        self.run(app, "Batch merging...", move |tools, cancel, emit| {
            engine::batch_merge(tools, &pairs, &output, cancel, emit).map(Done::Batch)
        });
    }

    fn update_ytdlp(&self) {
        self.with_app(|app| {
            if app.get_processing() || app.get_scanning() {
                return;
            }
            self.log.clear();
            let Some(options) = self.updates.clone() else {
                return self.add_line("Error: This system has no folder for application data.");
            };
            self.run(app, "Updating yt-dlp...", move |tools, cancel, emit| {
                engine::update_ytdlp(tools, &options, cancel, emit).map(Done::Update)
            });
        });
    }

    fn run(
        &self,
        app: &App,
        status: &str,
        work: impl FnOnce(&Tools, &CancelToken, engine::Emit) -> Result<Done, AppError> + Send + 'static,
    ) {
        app.set_status(status.into());
        app.set_progress(-1.0);
        app.set_processing(true);

        let cancel = CancelToken::default();
        let tools = self.tools.borrow().clone();
        let (token, outbox) = (cancel.clone(), self.outbox.clone());
        let thread = std::thread::spawn(move || {
            let result = work(&tools, &token, &|event| outbox.send(Message::Engine(event)));
            outbox.send(Message::Finished(result));
        });
        self.job.replace(Some(Job { cancel, thread }));
    }

    fn cancel(&self) {
        if is_cancelled(&self.job) {
            return;
        }
        if let Some(job) = &*self.job.borrow() {
            job.cancel.cancel();
            self.add_line("Operation cancelled by user.");
            self.with_app(|app| app.set_status("Cancelled".into()));
        }
    }

    fn scan(&self) {
        self.with_app(|app| {
            let folder = PathBuf::from(trimmed(app.get_cache_folder()));
            if folder.as_os_str().is_empty() || app.get_processing() || app.get_scanning() {
                return;
            }
            self.log.clear();
            self.add_line(&format!("Scanning: {}", folder.display()));
            app.set_scanning(true);
            let outbox = self.outbox.clone();
            std::thread::spawn(move || {
                let found = scan(&folder);
                outbox.send(Message::Scanned(folder, found));
            });
        });
    }

    fn paste_url(&self) {
        // Nothing to paste when the clipboard holds no text.
        if let Ok(url) = arboard::Clipboard::new().and_then(|mut board| board.get_text()) {
            self.with_app(|app| app.set_url(url.trim().into()));
        }
    }

    fn copy_log(&self) {
        let lines: Vec<_> = self.log.iter().map(|line| line.text.to_string()).collect();
        let copied =
            arboard::Clipboard::new().and_then(|mut board| board.set_text(lines.join("\n")));
        let status = match copied {
            Ok(()) => "Log copied".into(),
            Err(e) => format!("Could not copy the log: {e}"),
        };
        self.with_app(|app| {
            if !app.get_processing() {
                app.set_status(status.into());
            }
        });
    }

    /// Show what the worker thread sent.
    fn drain(&self) {
        while let Ok(message) = self.inbox.try_recv() {
            self.with_app(|app| match message {
                Message::Engine(event) => self.show(app, event),
                Message::Finished(result) => self.finish(app, result),
                Message::Scanned(folder, found) => self.show_pairs(app, &folder, found),
                Message::Checked(ytdlp, version) => {
                    // Older news than an update.
                    if !is_cancelled(&self.check) {
                        self.use_ytdlp(app, ytdlp, &version);
                    }
                }
            });
        }
    }

    fn show(&self, app: &App, event: Event) {
        if is_cancelled(&self.job) {
            return; // sent before the worker noticed
        }
        match event {
            Event::Log(line) => self.add_line(&line),
            Event::DownloadProgress { percent, eta } => {
                app.set_progress(percent as f32);
                let mut status = format!("Downloading... {percent:.1}%");
                if !eta.is_empty() {
                    status += &format!(" ETA {eta}");
                }
                app.set_status(status.into());
            }
            Event::UpdateProgress { percent } => app.set_progress(percent as f32),
            Event::BatchProgress {
                current,
                total,
                title,
                ok: _,
            } => {
                app.set_progress(current as f32 / total as f32 * 100.0);
                app.set_status(format!("Batch: {current}/{total} - {title}").into());
            }
        }
    }

    fn finish(&self, app: &App, result: Result<Done, AppError>) {
        let (line, status) = match result {
            Ok(Done::Download) => (
                "\nDownload complete!".into(),
                "Download complete!".to_string(),
            ),
            Ok(Done::Merge { size_mb }) => (
                format!("\nMerged! ({size_mb:.1} MB)"),
                format!("Done! {size_mb:.1} MB"),
            ),
            Ok(Done::Batch(BatchResult { ok, failed })) => (
                format!("\nDone: {ok} OK, {failed} failed"),
                format!("Batch done: {ok} OK, {failed} failed"),
            ),
            Ok(Done::Update(update)) => {
                if let Some(check) = &*self.check.borrow() {
                    check.cancel.cancel();
                }
                let version = &update.version;
                let status = if update.updated {
                    format!("yt-dlp updated to {version}")
                } else {
                    format!("yt-dlp is up to date ({version})")
                };
                self.use_ytdlp(app, update.ytdlp, version);
                (format!("\n{status}"), status)
            }
            // `cancel` has already said so.
            Err(AppError::Cancelled) => (String::new(), "Cancelled".into()),
            Err(e) => (format!("Error: {e}"), "Error".into()),
        };
        if !line.is_empty() {
            self.add_line(&line);
        }
        app.set_status(status.into());
        app.set_processing(false);
        app.set_progress(-1.0);
        self.job.take();
    }

    fn show_pairs(&self, app: &App, folder: &Path, found: Result<Vec<CachePair>, AppError>) {
        app.set_scanning(false);
        let pairs = match found {
            Ok(pairs) => pairs,
            Err(e) => return self.add_line(&format!("Error: {e}")),
        };
        if pairs.is_empty() {
            self.add_line("No video+audio pairs found.");
            app.set_status("No pairs found".into());
        } else {
            for (i, pair) in pairs.iter().enumerate() {
                self.add_line(&format!("Found: {}. {}", i + 1, pair.title));
            }
            self.add_line(&format!("\nTotal: {} pairs", pairs.len()));
            app.set_status(format!("Found {} pairs", pairs.len()).into());
            if app.get_batch_output().is_empty() {
                app.set_batch_output(text(&folder.join("merged_output")));
            }
        }
        let titles: Vec<SharedString> = pairs.iter().map(|p| p.title.as_str().into()).collect();
        app.set_pairs(ModelRc::new(VecModel::from(titles)));
        self.pairs.replace(pairs);
    }

    fn add_line(&self, line: &str) {
        self.log.push(LogLine {
            text: line.into(),
            kind: kind(line),
        });
    }

    fn with_app(&self, f: impl FnOnce(&App)) {
        if let Some(window) = self.window.upgrade() {
            f(&window.global::<App>());
        }
    }
}

fn is_cancelled(job: &RefCell<Option<Job>>) -> bool {
    let job = job.borrow();
    job.as_ref().is_some_and(|job| job.cancel.is_cancelled())
}

fn kind(line: &str) -> LineKind {
    let line = line.to_lowercase();
    let has = |words: [&str; 3]| words.iter().any(|word| line.contains(word));
    // "Done: 3 OK, 0 failed" is good news.
    if has(["error", "failed", "fatal"]) && !line.contains(" 0 failed") {
        LineKind::Bad
    } else if has(["done", "complete", "success"]) {
        LineKind::Good
    } else {
        LineKind::Plain
    }
}

fn trimmed(text: SharedString) -> String {
    text.trim().into()
}

fn text(path: &Path) -> SharedString {
    path.to_string_lossy().as_ref().into()
}
