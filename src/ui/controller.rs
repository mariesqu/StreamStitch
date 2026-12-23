//! Runs what the list asks for on worker threads and shows how it goes.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel, Weak};
use streamstitch::core::cache_scanner::{scan, CachePair};
use streamstitch::core::error::AppError;
use streamstitch::core::process::CancelToken;
use streamstitch::core::settings::Settings;
use streamstitch::core::tools::Tools;
use streamstitch::core::version::Version;
use streamstitch::engine::{
    self, EmitJob, Event, FolderResult, JobEvent, LinkInfo, Place, Saved, Update, UpdateOptions,
};

use super::item::{Files, Folder, Item, Link, Work};
use super::queue::{Queue, Row as QueueRow, Start, State, Update as UpdateState};
use super::words::{self, Usual, BROWSERS, USUALS};
use super::{App, MainWindow, Row};

const NO_BROWSER: &str = "None";
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// What the window works with. A test gives its own.
pub struct Setup {
    pub tools: Tools,
    /// `None` when there is no folder for them.
    pub updates: Option<UpdateOptions>,
    /// `None` when there is no folder for it.
    pub settings_file: Option<PathBuf>,
    /// Selects a file in the file manager.
    pub show_file: fn(&Path) -> io::Result<()>,
}

/// From the worker threads to the UI thread. The number is the row.
enum Message {
    Event(i32, JobEvent),
    Finished(i32, Outcome),
    Update(Event),
    Updated(Result<Update, AppError>),
    /// The yt-dlp to use, found by the check at the start.
    Checked(PathBuf, Version),
    NeedsRepair(i32, PathBuf),
}

enum Outcome {
    Saved(Result<Saved, AppError>),
    Joined(Result<FolderResult, AppError>),
    LookedUp(Result<LinkInfo, AppError>),
    Scanned(Result<Vec<CachePair>, AppError>),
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
    /// The yt-dlp in it changes with an update.
    tools: RefCell<Tools>,
    updates: Option<UpdateOptions>,
    settings_file: Option<PathBuf>,
    show_file: fn(&Path) -> io::Result<()>,
    settings: RefCell<Settings>,
    queue: RefCell<Queue<Item>>,
    /// The rows that may look different since the last `refresh`.
    changed: RefCell<BTreeSet<i32>>,
    model: Rc<VecModel<Row>>,
    /// With the row that each one is for.
    jobs: RefCell<Vec<(i32, Job)>>,
    check: RefCell<Option<Job>>,
    update: RefCell<Option<Job>>,
    closing: Cell<bool>,
    /// When the button of a closed row last removed it.
    removed_at: Cell<Option<Instant>>,
    /// What the places of all links have in common.
    place: Place,
    inbox: Receiver<Message>,
    outbox: Outbox,
}

impl Controller {
    /// `wake` is called from any thread and must make the UI thread call the
    /// window's `drain`.
    pub fn new(
        window: &MainWindow,
        setup: Setup,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Rc<Self> {
        let (sender, inbox) = channel();
        let settings = setup.settings_file.as_deref().map(Settings::load);
        let controller = Rc::new(Self {
            window: window.as_weak(),
            tools: RefCell::new(setup.tools),
            updates: setup.updates,
            settings_file: setup.settings_file,
            show_file: setup.show_file,
            settings: RefCell::new(settings.unwrap_or_default()),
            queue: RefCell::new(Queue::new()),
            changed: RefCell::default(),
            model: Rc::default(),
            jobs: RefCell::default(),
            check: RefCell::default(),
            update: RefCell::default(),
            closing: Cell::new(false),
            removed_at: Cell::default(),
            place: Place::default(),
            inbox,
            outbox: Outbox {
                sender,
                wake: Arc::new(wake),
            },
        });
        controller.connect(&window.global::<App>());
        controller.show_settings();
        controller.show_status();
        controller.check_ytdlp();
        controller
    }

    fn connect(self: &Rc<Self>, app: &App) {
        let usuals: VecModel<SharedString> = USUALS.iter().map(|u| u.label.into()).collect();
        let browsers: VecModel<SharedString> = BROWSERS.iter().map(|b| (*b).into()).collect();
        let or_none = [NO_BROWSER].into_iter().chain(BROWSERS);
        let or_none: VecModel<SharedString> = or_none.map(SharedString::from).collect();
        app.set_usuals(ModelRc::new(usuals));
        app.set_browsers(ModelRc::new(browsers));
        app.set_browsers_or_none(ModelRc::new(or_none));
        app.set_rows(ModelRc::from(Rc::clone(&self.model)));

        let on = |action: fn(&Self)| {
            let weak = Rc::downgrade(self);
            move || {
                if let Some(controller) = weak.upgrade() {
                    action(&controller);
                }
            }
        };
        app.on_save(on(|c| c.add_links(false)));
        app.on_choose(on(|c| c.add_links(true)));
        app.on_links_edited(on(|c| c.notice("")));
        app.on_join_files(on(Self::add_files));
        app.on_update_ytdlp(on(Self::ask_for_update));
        app.on_stop_update(on(Self::stop_update));
        app.on_close_update(on(|c| c.say_update("", false)));
        app.on_drain(on(Self::drain));

        // The number is a row, or an entry of a select.
        let on_number = |action: fn(&Self, i32)| {
            let weak = Rc::downgrade(self);
            move |number| {
                if let Some(controller) = weak.upgrade() {
                    action(&controller, number);
                }
            }
        };
        app.on_toggle(on_number(|c, id| {
            c.change(id, |row| row.item.open = !row.item.open);
        }));
        app.on_toggle_log(on_number(|c, id| {
            c.change(id, |row| row.item.log_shown = !row.item.log_shown);
        }));
        app.on_act(on_number(Self::act));
        app.on_go(on_number(Self::go));
        app.on_remove(on_number(Self::remove));
        app.on_show_file(on_number(Self::show_result));
        app.on_copy_log(on_number(Self::copy_log));
        app.on_set_usual(on_number(Self::set_usual));
        app.on_set_browser(on_number(Self::set_browser));

        let on_part = |action: fn(&Self, i32, usize)| {
            let weak = Rc::downgrade(self);
            move |id, index| {
                if let (Some(controller), Ok(index)) = (weak.upgrade(), usize::try_from(index)) {
                    action(&controller, id, index);
                }
            }
        };
        app.on_choose_video(on_part(|c, id, index| {
            c.change_link(id, |link| link.choose_video(index));
        }));
        app.on_choose_audio(on_part(|c, id, index| {
            c.change_link(id, |link| link.choose_audio(index));
        }));
        // 0 is no browser.
        app.on_set_row_browser(on_part(|c, id, index| {
            if index <= BROWSERS.len() {
                c.change_link(id, |link| link.asked_browser = index.checked_sub(1));
            }
        }));
        app.on_show_pair(on_part(Self::show_pair));
    }

    /// Stop what is running, so that no child outlives the app.
    pub fn shut_down(&self) {
        self.closing.set(true);
        let mut jobs: Vec<_> = self.jobs.take().into_iter().map(|(_, job)| job).collect();
        jobs.extend(self.check.take());
        jobs.extend(self.update.take());
        for job in &jobs {
            job.cancel.cancel();
        }
        for job in jobs {
            let _ = job.thread.join();
        }
        for (_, item) in self.queue.borrow().items() {
            if let Work::Link(link) = &item.work {
                link.place.clear();
            }
        }
    }

    // ── What the buttons do ─────────────────────────────────────────────────

    fn add_links(&self, choose: bool) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let app = window.global::<App>();
        let text = app.get_links();
        let settings = self.settings.borrow().clone();
        let items: Vec<_> = words::links(&text)
            .into_iter()
            .map(|url| {
                let folder = settings.folder.clone();
                let (usual, browser) = (usual(&settings), browser(&settings));
                let link = Link::new(url, folder, usual, browser, choose, self.place.beside());
                let item = Item::new(Work::Link(Box::new(link)), choose);
                (Some(url.into()), item)
            })
            .collect();
        if items.is_empty() {
            return self.notice("Paste the link of a video first.");
        }
        let state = if choose {
            State::LookingUp
        } else {
            State::Waiting
        };
        app.set_links("".into());
        self.add(state, items);
    }

    fn add_files(&self) {
        let item = Item::new(Work::Files(Files::default()), true);
        self.add(State::ToChoose, vec![(None, item)]);
    }

    /// The folder dialog's answer.
    pub fn add_folder(&self, path: PathBuf) {
        let item = Item::new(Work::Folder(Folder::new(path)), true);
        self.add(State::LookingUp, vec![(None, item)]);
    }

    fn add(&self, state: State, items: Vec<(Option<String>, Item)>) {
        let ids = self.queue.borrow_mut().add(state, items);
        for (position, id) in ids.into_iter().enumerate() {
            let row = Row {
                id,
                ..Row::default()
            };
            self.model.insert(position, row);
            self.changed.borrow_mut().insert(id);
        }
        self.refresh();
        self.with_app(|app| {
            app.set_notice("".into());
            app.set_settings_open(false);
            app.set_added(app.get_added() + 1);
        });
    }

    /// The button of a closed row.
    fn act(&self, id: i32) {
        match self.with_row(id, |row| (row.state, row.link.is_some())) {
            Some((State::Done, _)) => self.show_result(id),
            Some((State::Running, _) | (State::LookingUp, true)) => self.stop(id),
            Some(_) => {
                // The second half of a double click is on the row below, which
                // has just moved up.
                let last = self.removed_at.get();
                if last.is_none_or(|at| at.elapsed() > DOUBLE_CLICK) {
                    self.removed_at.set(Some(Instant::now()));
                    self.remove(id);
                }
            }
            None => {}
        }
    }

    /// The main button of an open row.
    fn go(&self, id: i32) {
        self.change(id, |row| {
            let again = matches!(row.state, State::Failed | State::Stopped);
            if !again && row.state != State::ToChoose {
                return;
            }
            let looks_up = match &mut row.item.work {
                Work::Link(link) => {
                    link.browser = link.asked_browser;
                    link.choose && link.info.is_none()
                }
                Work::Files(files) if files.ready().is_err() => return,
                Work::Files(_) => false,
                Work::Folder(folder) => folder.count() == 0,
            };
            row.item.start_over();
            row.state = if looks_up {
                State::LookingUp
            } else {
                State::Waiting
            };
        });
    }

    /// The row stays as it is until its thread has ended.
    fn stop(&self, id: i32) {
        for (row, job) in &*self.jobs.borrow() {
            if *row == id {
                job.cancel.cancel();
            }
        }
        self.change(id, |row| {
            if !row.busy {
                row.state = State::Stopped; // it waited for an update
                row.item.open = true;
            }
        });
    }

    fn remove(&self, id: i32) {
        let position = self.queue.borrow_mut().remove(id);
        if let Some(position) = position {
            self.model.remove(position);
            self.refresh();
        }
    }

    fn show_result(&self, id: i32) {
        let path = self.with_row(id, |row| row.item.result().map(Path::to_path_buf));
        self.show_in_file_manager(path.flatten());
    }

    fn show_pair(&self, id: i32, index: usize) {
        let path = self.with_row(id, |row| match &row.item.work {
            Work::Folder(folder) => folder.saved(index).map(Path::to_path_buf),
            _ => None,
        });
        self.show_in_file_manager(path.flatten());
    }

    fn show_in_file_manager(&self, path: Option<PathBuf>) {
        let Some(path) = path else { return };
        match (self.show_file)(&path) {
            Ok(()) => self.notice(""),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                self.notice(&format!("This is not there any more: {}", path.display()));
            }
            Err(e) => self.notice(&format!("Could not show {}: {e}", path.display())),
        }
    }

    fn copy_log(&self, id: i32) {
        let Some(text) = self.with_row(id, |row| row.item.log.text()) else {
            return;
        };
        let copied = arboard::Clipboard::new().and_then(|mut board| board.set_text(text.as_str()));
        match copied {
            Ok(()) => self.notice(""),
            Err(e) => self.notice(&format!("Could not copy the log: {e}")),
        }
    }

    // ── Files and folders, from the dialogs ─────────────────────────────────

    pub fn set_video(&self, id: i32, path: PathBuf) {
        let queue = self.queue.borrow();
        let others: Vec<_> = queue
            .items()
            .filter(|(other, _)| *other != id)
            .filter_map(|(_, item)| match &item.work {
                Work::Files(files) => files.output().map(Path::to_path_buf),
                _ => None,
            })
            .collect();
        drop(queue);
        let taken = |output: &Path| output.exists() || others.iter().any(|other| other == output);
        self.change_unless_started(id, |work| {
            if let Work::Files(files) = work {
                files.set_video(&path, taken);
            }
        });
        self.look_at_header(id, path);
    }

    pub fn set_audio(&self, id: i32, path: PathBuf) {
        self.change_unless_started(id, |work| {
            if let Work::Files(files) = work {
                files.set_audio(&path);
            }
        });
        self.look_at_header(id, path);
    }

    pub fn set_output(&self, id: i32, path: &Path) {
        self.change_unless_started(id, |work| {
            if let Work::Files(files) = work {
                files.set_output(path);
            }
        });
    }

    /// Where the row saves: a file for two files, else a folder.
    pub fn output(&self, id: i32) -> Option<PathBuf> {
        let output = self.with_row(id, |row| match &row.item.work {
            Work::Files(files) => files.output().map(Path::to_path_buf),
            Work::Link(link) => Some(link.folder.clone()),
            Work::Folder(folder) => Some(folder.output.clone()),
        });
        output.flatten()
    }

    pub fn set_place(&self, id: i32, place: PathBuf) {
        self.change_unless_started(id, |work| match work {
            Work::Link(link) => link.folder = place,
            Work::Folder(folder) => folder.output = place,
            Work::Files(_) => {}
        });
    }

    /// Not on this thread: the disk may be slow.
    fn look_at_header(&self, id: i32, path: PathBuf) {
        let outbox = self.outbox.clone();
        std::thread::spawn(move || {
            if engine::needs_repair(&path) {
                outbox.send(Message::NeedsRepair(id, path));
            }
        });
    }

    // ── The settings ────────────────────────────────────────────────────────

    pub fn folder(&self) -> PathBuf {
        self.settings.borrow().folder.clone()
    }

    pub fn set_folder(&self, folder: PathBuf) {
        self.change_settings(|settings| settings.folder = folder);
    }

    fn set_usual(&self, index: i32) {
        if let Some(usual) = usize::try_from(index).ok().and_then(|i| USUALS.get(i)) {
            self.change_settings(|settings| settings.usual = usual.key.into());
        }
    }

    /// 0 is no browser.
    fn set_browser(&self, index: i32) {
        let index = usize::try_from(index - 1).ok();
        let name = index.and_then(|i| BROWSERS.get(i)).unwrap_or(&NO_BROWSER);
        self.change_settings(|settings| settings.browser = (*name).into());
    }

    fn change_settings(&self, change: impl FnOnce(&mut Settings)) {
        change(&mut self.settings.borrow_mut());
        if let Some(file) = &self.settings_file {
            match self.settings.borrow().save(file) {
                Ok(()) => self.notice(""),
                Err(e) => self.notice(&format!("Could not keep the settings: {e}")),
            }
        }
        self.show_settings();
        self.show_status();
    }

    fn show_settings(&self) {
        let settings = self.settings.borrow();
        self.with_app(|app| {
            let key = usual(&settings).key;
            let index = USUALS.iter().position(|usual| usual.key == key);
            app.set_usual(index.unwrap_or(0) as i32);
            app.set_browser(browser(&settings).map_or(0, |index| index as i32 + 1));
            app.set_folder(settings.folder.to_string_lossy().as_ref().into());
        });
    }

    // ── yt-dlp and its update ───────────────────────────────────────────────

    /// Finds out which yt-dlp is the newest, while the app can be used: each
    /// one takes seconds to say its version.
    fn check_ytdlp(&self) {
        let Some(updates) = &self.updates else {
            return;
        };
        let folder = updates.folder.clone();
        let job = self.spawn(move |tools, cancel, outbox| {
            if let Ok(Some((ytdlp, version))) = tools.newest_ytdlp(&folder, cancel) {
                outbox.send(Message::Checked(ytdlp, version));
            }
        });
        self.check.replace(Some(job));
    }

    /// From the next job on.
    fn use_ytdlp(&self, ytdlp: PathBuf, version: &Version) {
        self.tools.borrow_mut().ytdlp = Some(ytdlp);
        self.with_app(|app| app.set_ytdlp(version.to_string().into()));
    }

    fn ask_for_update(&self) {
        if self.updates.is_none() {
            return self.say_update("This system has no folder for application data.", true);
        }
        if self.queue.borrow().update() != UpdateState::No {
            return;
        }
        self.queue.borrow_mut().ask_for_update();
        let text = "The yt-dlp update starts when nothing runs any more.";
        self.say_update(text, false);
        self.refresh();
    }

    fn start_update(&self) {
        let Some(options) = self.updates.clone() else {
            return;
        };
        self.say_update("Updating yt-dlp…", false);
        let job = self.spawn(move |tools, cancel, outbox| {
            let emit = |event| outbox.send(Message::Update(event));
            let result = engine::update_ytdlp(tools, &options, cancel, &emit);
            outbox.send(Message::Updated(result));
        });
        self.update.replace(Some(job));
    }

    fn stop_update(&self) {
        if let Some(job) = &*self.update.borrow() {
            return job.cancel.cancel();
        }
        self.queue.borrow_mut().finish_update();
        self.say_update("", false);
        self.refresh();
    }

    fn update_progress(&self, event: Event) {
        match event {
            Event::Log(line) => self.say_update(&line, false),
            Event::UpdateProgress { percent } => {
                self.say_update(&format!("Downloading yt-dlp: {percent:.0}%"), false);
            }
        }
    }

    fn finish_update(&self, result: Result<Update, AppError>) {
        self.update.take();
        self.queue.borrow_mut().finish_update();
        match result {
            Ok(update) => {
                if let Some(check) = &*self.check.borrow() {
                    check.cancel.cancel();
                }
                let version = &update.version;
                self.use_ytdlp(update.ytdlp, version);
                let text = if update.updated {
                    format!("yt-dlp updated to {version}")
                } else {
                    format!("yt-dlp is up to date ({version})")
                };
                self.say_update(&text, false);
            }
            Err(AppError::Cancelled) => self.say_update("The yt-dlp update was stopped.", false),
            Err(e) => {
                let text = format!("yt-dlp was not updated. {}", words::problem(&e));
                self.say_update(&text, true);
            }
        }
    }

    fn say_update(&self, text: &str, failed: bool) {
        self.with_app(|app| {
            app.set_update_text(text.into());
            app.set_update_failed(failed);
        });
    }

    // ── The work ────────────────────────────────────────────────────────────

    fn spawn(&self, work: impl FnOnce(&Tools, &CancelToken, &Outbox) + Send + 'static) -> Job {
        let cancel = CancelToken::default();
        let tools = self.tools.borrow().clone();
        let (token, outbox) = (cancel.clone(), self.outbox.clone());
        let thread = std::thread::spawn(move || work(&tools, &token, &outbox));
        Job { cancel, thread }
    }

    fn run(
        &self,
        id: i32,
        work: impl FnOnce(&Tools, &CancelToken, EmitJob) -> Outcome + Send + 'static,
    ) {
        let job = self.spawn(move |tools, cancel, outbox| {
            let emit = |event| outbox.send(Message::Event(id, event));
            let outcome = work(tools, cancel, &emit);
            outbox.send(Message::Finished(id, outcome));
        });
        self.jobs.borrow_mut().push((id, job));
    }

    /// Starts what the queue allows.
    fn start_next(&self) {
        while !self.closing.get() {
            let next = self.queue.borrow_mut().start_next();
            match next {
                None => return,
                Some(Start::Update) => self.start_update(),
                Some(Start::LookUp(id)) => self.start_lookup(id),
                Some(Start::Job(id)) => self.start_job(id),
            }
        }
    }

    fn start_lookup(&self, id: i32) {
        self.changed.borrow_mut().insert(id);
        self.with_row(id, |row| match &row.item.work {
            Work::Link(link) => {
                let (url, browser) = (link.url.clone(), link.cookie_browser());
                self.run(id, move |tools, cancel, emit| {
                    let browser = browser.as_deref();
                    Outcome::LookedUp(engine::look_up(tools, &url, browser, cancel, emit))
                });
            }
            // Not one of the jobs: it cannot be stopped, and starts no child.
            Work::Folder(folder) => {
                let (path, outbox) = (folder.path.clone(), self.outbox.clone());
                std::thread::spawn(move || {
                    outbox.send(Message::Finished(id, Outcome::Scanned(scan(&path))));
                });
            }
            Work::Files(_) => {}
        });
    }

    fn start_job(&self, id: i32) {
        self.changed.borrow_mut().insert(id);
        self.with_row(id, |row| match &mut row.item.work {
            Work::Link(link) => {
                let (options, place) = (link.options(), link.place.clone());
                self.run(id, move |tools, cancel, emit| {
                    Outcome::Saved(engine::save(tools, &options, &place, cancel, emit))
                });
            }
            Work::Files(files) => {
                let ready = files.ready();
                self.run(id, move |tools, cancel, emit| {
                    Outcome::Saved(match ready {
                        Ok((video, audio, output)) => {
                            engine::join(tools, &video, &audio, &output, cancel, emit)
                        }
                        Err(reason) => Err(AppError::Other(reason.into())),
                    })
                });
            }
            Work::Folder(folder) => {
                let (pairs, output) = (folder.next_batch(), folder.output.clone());
                self.run(id, move |tools, cancel, emit| {
                    Outcome::Joined(engine::join_folder(tools, &pairs, &output, cancel, emit))
                });
            }
        });
    }

    fn finish(&self, id: i32, outcome: Outcome) {
        let mut stopped = false;
        self.jobs.borrow_mut().retain(|(row, job)| {
            stopped |= *row == id && job.cancel.is_cancelled();
            *row != id
        });
        let state = self.with_row(id, |row| {
            let result = take_in(&mut row.item, outcome);
            match result {
                // The answer to a lookup came just before the stop.
                Ok(State::ToChoose) if stopped => {
                    if let Work::Link(link) = &mut row.item.work {
                        // Else a new try would save what nobody chose.
                        link.info = None;
                    }
                    State::Stopped
                }
                Ok(state) => state,
                Err(AppError::Cancelled) => State::Stopped,
                Err(_) if stopped => State::Stopped,
                Err(e) => {
                    row.item.fail(&e);
                    State::Failed
                }
            }
        });
        // Else the row was removed during a scan.
        if let Some(state) = state {
            self.queue.borrow_mut().finish(id, state);
            if state == State::Stopped {
                self.with_row(id, |row| row.item.open = true);
            }
            self.changed.borrow_mut().insert(id);
        }
    }

    /// Show what the worker threads sent.
    fn drain(&self) {
        while let Ok(message) = self.inbox.try_recv() {
            match message {
                Message::Event(id, event) => {
                    self.with_row(id, |row| row.item.read(event));
                    self.changed.borrow_mut().insert(id);
                }
                Message::Finished(id, outcome) => self.finish(id, outcome),
                Message::Update(event) => self.update_progress(event),
                Message::Updated(result) => self.finish_update(result),
                Message::Checked(ytdlp, version) => {
                    let check = self.check.borrow();
                    // Older news than an update.
                    if !check.as_ref().is_some_and(|c| c.cancel.is_cancelled()) {
                        self.use_ytdlp(ytdlp, &version);
                    }
                }
                Message::NeedsRepair(id, path) => {
                    self.change_files(id, |files| files.needs_repair(&path));
                }
            }
        }
        self.refresh();
    }

    // ── What the window shows ───────────────────────────────────────────────

    /// Starts what may start, and shows what has changed. Only the rows that
    /// did are set, and in place, so that no row loses the keyboard.
    fn refresh(&self) {
        self.start_next();
        for id in self.changed.take() {
            let mut queue = self.queue.borrow_mut();
            let Some(position) = queue.position(id) else {
                continue;
            };
            let Some(look) = queue.get_mut(id).map(|row| row.item.look(id, row.state)) else {
                continue;
            };
            drop(queue);
            if self.model.row_data(position).as_ref() != Some(&look) {
                self.model.set_row_data(position, look);
            }
        }
        self.show_status();
    }

    fn show_status(&self) {
        let queue = self.queue.borrow();
        let status = queue.summary().unwrap_or_else(|| {
            let folder = words::name(&self.settings.borrow().folder);
            format!("Saving to {folder}")
        });
        let tools = self.tools.borrow();
        self.with_app(|app| {
            app.set_status(status.into());
            app.set_updating(queue.update() != UpdateState::No);
            app.set_ytdlp_missing(tools.ytdlp.is_none());
            app.set_ffmpeg_missing(tools.ffmpeg.is_none());
        });
    }

    fn notice(&self, text: &str) {
        self.with_app(|app| app.set_notice(text.into()));
    }

    fn change(&self, id: i32, change: impl FnOnce(&mut QueueRow<Item>)) {
        if self.with_row(id, change).is_some() {
            self.changed.borrow_mut().insert(id);
            self.refresh();
        }
    }

    /// For the answer of a dialog, which may come when the row already runs:
    /// it then keeps saying what it really does.
    fn change_unless_started(&self, id: i32, change: impl FnOnce(&mut Work)) {
        self.change(id, |row| {
            if !matches!(row.state, State::Waiting | State::Running | State::Done) {
                change(&mut row.item.work);
            }
        });
    }

    fn change_link(&self, id: i32, change: impl FnOnce(&mut Link)) {
        self.change(id, |row| {
            if let Work::Link(link) = &mut row.item.work {
                change(link);
            }
        });
    }

    fn change_files(&self, id: i32, change: impl FnOnce(&mut Files)) {
        self.change(id, |row| {
            if let Work::Files(files) = &mut row.item.work {
                change(files);
            }
        });
    }

    fn with_row<R>(&self, id: i32, f: impl FnOnce(&mut QueueRow<Item>) -> R) -> Option<R> {
        self.queue.borrow_mut().get_mut(id).map(f)
    }

    fn with_app(&self, f: impl FnOnce(&App)) {
        if let Some(window) = self.window.upgrade() {
            f(&window.global::<App>());
        }
    }
}

/// Keeps the result of a thread in the item. Returns the state it leads to.
fn take_in(item: &mut Item, outcome: Outcome) -> Result<State, AppError> {
    match outcome {
        Outcome::Saved(saved) => {
            item.saved = Some(saved?);
            Ok(State::Done)
        }
        Outcome::Joined(result) => {
            let FolderResult { ok, failed } = result?;
            if failed == 0 {
                return Ok(State::Done);
            }
            let count = match &item.work {
                Work::Folder(folder) => folder.count(),
                _ => (ok + failed) as usize,
            };
            Err(AppError::Other(format!(
                "{failed} of {count} could not be joined. The reason is below."
            )))
        }
        Outcome::LookedUp(info) => {
            let info = info?;
            if let Work::Link(link) = &mut item.work {
                link.offer(info);
            }
            Ok(State::ToChoose)
        }
        Outcome::Scanned(pairs) => {
            let pairs = pairs?;
            if pairs.is_empty() {
                let text = "No video.m4s with an audio.m4s next to it was found in this folder.";
                return Err(AppError::Other(text.into()));
            }
            if let Work::Folder(folder) = &mut item.work {
                folder.set_pairs(pairs);
            }
            Ok(State::ToChoose)
        }
    }
}

fn usual(settings: &Settings) -> &'static Usual {
    let is_it = |usual: &&Usual| usual.key == settings.usual;
    USUALS.iter().find(is_it).unwrap_or(&USUALS[0])
}

/// Index in `BROWSERS`.
fn browser(settings: &Settings) -> Option<usize> {
    let chosen = &settings.browser;
    BROWSERS
        .iter()
        .position(|name| name.eq_ignore_ascii_case(chosen))
}
