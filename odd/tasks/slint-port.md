# Port StreamStitch to Quill's stack

Replace Tauri + SolidJS with a single Rust crate and a Slint UI, as in Quill.
Branch: `feat/slint-port`. Keep Windows, macOS (Intel and ARM) and Linux.

## Specs

- S1: "can we make it the same stack as Quill?" One Rust crate at the repository root, Slint UI (winit, Skia), no Tauri, Node or webview.
- S2: "Port it, keep all platforms": "Work on a branch; keep Windows, macOS and Linux, including new packaging for each". The release still ships the setup.exe, msi, dmg (x64 and aarch64), deb, rpm and AppImage.
- S3: The app does what v1.0.0 does: URL download, manual merge, batch merge, tool status, log, progress, cancel, with the same labels and messages.
- S4: `ffmpeg` and `yt-dlp` stay bundled and are found without a system install.
- S5: Tauri is removed only once the new app matches it.
- S6: "have the possibility to update the library we use for downloads without recompilong, so just an uodate button that will pull the latest version to keep enhancements and bugfixes up-to-date". An update button for yt-dlp, used from the next download on, without a restart. ffmpeg is not part of it.
- S7: "Queue + Two Threads combination", then "combinated UI looks great, lets implemen tit". The window becomes `design/simpler-streamstitch/04-queue-of-threads.html`. Everything S3 lets a person do stays possible.

## Design

Layout: `src/core` and `src/engine` in the library (no Slint types), `src/ui` in the binary. Plain threads, no tokio.

```rust
// core::error::AppError: the variants and messages of src-tauri/src/error.rs, no serde.
// core::m4s: moved as is, with its tests.
// core::cache_scanner
pub struct CachePair { pub video_path: PathBuf, pub audio_path: PathBuf, pub title: String }
pub fn scan(folder: &Path) -> Result<Vec<CachePair>, AppError>; // FileNotFound if not a directory
// core::tools
#[derive(Clone, Default)]
pub struct Tools { pub ytdlp: Option<PathBuf>, pub ffmpeg: Option<PathBuf> }
impl Tools { pub fn find() -> Self }
// core::process
#[derive(Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>); // cancel(), is_cancelled()
// engine
pub enum Event {
    Log(String),
    DownloadProgress { percent: f64, eta: String },
    BatchProgress { current: u32, total: u32, title: String, ok: bool },
}
pub type Emit<'a> = &'a (dyn Fn(Event) + Sync);
pub struct DownloadOptions { pub url: String, pub output_dir: String, pub quality: String, pub format: String, pub cookie_browser: Option<String> }
pub struct MergeOptions { pub video_path: PathBuf, pub audio_path: PathBuf, pub output_path: PathBuf, pub fix_headers: bool }
pub fn download(&Tools, &DownloadOptions, &CancelToken, Emit) -> Result<(), AppError>;
pub fn merge(&Tools, &MergeOptions, &CancelToken, Emit) -> Result<f64 /* MB */, AppError>;
pub fn batch_merge(&Tools, &[CachePair], output_folder: &Path, &CancelToken, Emit) -> Result<BatchResult { ok: u32, failed: u32 }, AppError>;
```

- D1: Tools are looked up in this order: `bin/` next to the exe (Windows), `../Resources/bin/` (macOS app), `../libexec/streamstitch/bin/` (deb, rpm, AppImage), then `PATH`. Names: `yt-dlp`, `ffmpeg`, with `.exe` on Windows.
- D2: yt-dlp gets `--ffmpeg-location <path>` when ffmpeg was found bundled, since it is no longer on `PATH`.
- D3: Cancel stops the whole process tree (yt-dlp is a PyInstaller file that starts a child): a process group on Unix, `taskkill /T /F` on Windows. A cancel always returns `AppError::Cancelled`, also from a batch.
- D4: Children get no stdin (ffmpeg reads it) and no console window on Windows.
- D5: The MSI keeps the UpgradeCode Tauri derived, `8EC3F608-5145-51A8-8DB1-3EE2CBB623C4` (UUIDv5 DNS of `StreamStitch.exe.app.x64`), so it replaces v1.0.0. The NSIS installer keeps product name `StreamStitch` and publisher `streamstitch` for the same reason. cargo-packager derives another code, so it needs a WiX template.
- D6: Tools are packaged in a `bin/` of their own, not as external binaries: the deb must not own `/usr/bin/ffmpeg`. On Linux they are not under `usr/lib` either, where linuxdeploy sets the rpath of every program. yt-dlp must never be stripped (it breaks PyInstaller files).
- D7: An update is a private copy in `<data_local_dir>/StreamStitch/updates/yt-dlp[.exe]` (crate `dirs`): the installed app is often read-only or signed. Not in `bin/`: on Windows the setup.exe installs to `%LOCALAPPDATA%\StreamStitch`, so that is the bundled one. The lookup is: this copy or the bundled one, whichever is newer, then `PATH`. The app starts with the bundled one and compares `--version` of both on a background thread (each takes seconds), so a copy that does not run, or is older than the bundled one after an app upgrade, is never used. The header shows the version in use.
- D8: The app downloads the update itself, not with `yt-dlp -U`: that uses GitHub's API, which answered "HTTP Error 403: rate limit exceeded" when tried, a limit per IP address. Instead: read the tag from the `Location` of `https://github.com/yt-dlp/yt-dlp/releases/latest` without following it; stop if it is not newer than the version in use; then get `SHA2-256SUMS` and the file (`yt-dlp.exe`, `yt-dlp_macos`, `yt-dlp_linux`) from `/releases/download/<tag>/`.
- D9: The new file goes to a temporary file in the same folder. It replaces the copy, by rename, only after its SHA-256 matches, it is executable, and its `--version` gives the tag. Any failure or a cancel leaves what was in use untouched and leaves no temporary file.
- D10: HTTPS with `ureq` 3, features `rustls`, `platform-verifier`, `win-system-proxy`: company networks add their own certificates and proxies, which the system knows. Only https URLs outside tests. A read timeout, so that a dead connection ends.
- D11: The engine gets new functions beside the old ones, with their own event type, so that each commit builds. The old `download`, `merge`, `batch_merge` and the events only they use are removed once the new window is in.

```rust
pub enum JobEvent {
    Log(String),
    Title { title: String, height: Option<u32>, language: Option<String> },
    Stream { kind: StreamKind, received: u64, total: Option<u64>, eta: Option<u64>, done: bool },
    Joining,                              // both streams are here, or a merge started
    PairStarted { index: usize },         // join_folder only
    PairFinished { index: usize, result: Result<Saved, String> },
}
pub enum StreamKind { Video, Audio, Both } // Both: one file that has the two
pub type EmitJob<'a> = &'a (dyn Fn(JobEvent) + Sync);
pub enum Container { Mp4, Mkv, Mp3 }
pub enum Pick {
    Usual { max_height: Option<u32> },
    Chosen { video: Option<String>, audio: Option<String> }, // yt-dlp format ids
}
pub struct SaveOptions { pub url: String, pub folder: PathBuf, pub container: Container, pub pick: Pick, pub cookie_browser: Option<String> }
pub struct Saved { pub path: PathBuf, pub size: u64, pub files: u32, pub already_there: bool, pub repaired: bool }
pub struct LinkInfo { pub title: String, pub duration: Option<f64>, pub videos: Vec<VideoChoice>, pub audios: Vec<AudioChoice> }
pub struct VideoChoice { pub id: String, pub height: Option<u32>, pub size: Option<u64>, pub has_audio: bool }
pub struct AudioChoice { pub id: String, pub language: Option<String>, pub size: Option<u64> }
pub fn save(&Tools, &SaveOptions, &CancelToken, EmitJob) -> Result<Saved, AppError>;
pub fn look_up(&Tools, url: &str, cookie_browser: Option<&str>, &CancelToken, EmitJob) -> Result<LinkInfo, AppError>;
pub fn join(&Tools, video: &Path, audio: &Path, output: &Path, &CancelToken, EmitJob) -> Result<Saved, AppError>;
pub fn join_folder(&Tools, &[CachePair], folder: &Path, &CancelToken, EmitJob) -> Result<BatchResult, AppError>;
pub fn needs_repair(path: &Path) -> bool; // the header has padding
// AppError gets SignInNeeded: "This video needs you to be signed in"
// core::reveal::show_file(path: &Path) -> io::Result<()>: selects it in Finder or Explorer, opens its folder on Linux
// core::settings::Settings { folder: PathBuf, usual: String, browser: String }: load(file) and save(file); a missing or broken file gives the defaults
```

- D12: `save` reads yt-dlp through `--progress-template` and `--print`, not by parsing its messages. Tried: a DASH link gives one series of lines per stream, with `info.vcodec` or `info.acodec` as `none`, then `[Merger]`; `--print` needs `--no-simulate --no-quiet`. The lines for the app are not shown in the log.
- D13: Two jobs run at a time, in the order in which they were added (new rows show on top); the others wait. A lookup is not a job and starts at once. Two rows with the same link never run together. A yt-dlp update waits until nothing runs, and nothing new starts until it is over.
- D14: Settings holds the output folder (Downloads at first) and the browser to sign in with ("None" at first). The select in the top bar holds every quality and format of v1.0.0. All three are kept between starts in `<config_dir>/StreamStitch/settings.json`; the list is not.
- D15: Headers are always repaired when they have padding, so the checkbox of v1.0.0 goes. Pairs of a folder with the same title get " (2)", " (3)": v1.0.0 let them overwrite each other. A link whose file is already there says so instead of "saved".

## Tasks

- [x] T1 (S1, S3, S4): core and engine in the root crate, with tests. Worker.
- [x] T2 (S1, S3): Slint UI and its wiring, with headless tests. Inline.
- [x] T3 (S2, S4): packaging scripts, CI and release workflow. Worker. High risk (item 5).
- [x] T4 (S1, S5): remove Tauri and the web frontend, update the docs. Inline.
- [x] T5 (S6): the yt-dlp update button. Worker.
- [x] T6 (S7): the engine of D11, D12, D15, with tests. Worker.
- [x] T7 (S7): the window and its queue, D13 to D15, with tests. Worker.
- [x] T8 (S7): remove what the old window used, update the docs, check the whole. Inline.

## Log

- L1 (user): "can we make it the same stack as Quill?"
- L2 (user, choosing an option): "Port it, keep all platforms (Recommended)": "Work on a branch; keep Windows, macOS and Linux, including new packaging for each"
- L3: T1 and T2 checked: 26 engine and 11 UI tests pass. With only the bundled macOS tools and a bare PATH, the UI code downloaded an mp4 and an mp3 from a local server and merged two padded m4s pairs with Chinese titles; ffprobe confirms the streams. The app starts and opens its window; its look was checked only in the software-rendered pictures, since the screen tool has no macOS permission.
- L4: Added to v1.0.0 behaviour: a missing output folder is an error (it used to write to `/`), and a "Copy log" button, since the log can now be selected only line by line.
- L5: T3: the aarch64 dmg was built, mounted and checked. The x64 dmg, setup.exe, msi, deb, rpm and AppImage were not built and the workflows have not run: run release.yml by hand before tagging.
- L6: evermeet.cx answers 410 since its endpoint was closed, so both macOS targets take ffmpeg from ffmpeg.martin-riedl.de.
- L7 (user): "I would like also, have the possibility to update the library we use for downloads without recompilong, so just an uodate button that will pull the latest version to keep enhancements and bugfixes up-to-date"
- L8: An independent check found: the browser list showed "Chrome" again after a tab switch while another browser was in use (fixed, with a test); linuxdeploy would have changed the tools in `usr/lib` and stopped the Linux build (confirmed in its source, moved to `usr/libexec`). Prebuilt Skia archives exist for the feature sets of all four targets.
- L9: Differences from v1.0.0 kept on purpose, besides L4: a batch with 0 failures is green, not red; Start and Scan are off while the other runs; `--` before the URL; pasted URLs and folders are trimmed; a second Cancel logs nothing; output that is not UTF-8 is shown, not dropped; closing the app stops the job; secondary buttons are brighter; the window is not centred explicitly.
- L10: The tag v1.0.0 exists, so a release needs a new version in Cargo.toml and in the file names of the README.
- L11: The native review of the packaging commit alone approved it, with six non-blocking suggestions. Done: download timeouts and an all-or-nothing move. Left: the macOS ffmpeg has no pinned version or checksum, the release action is pinned by tag and not by commit, the tools are not run before packaging, and pull requests do not try the packaging. The app commit and the removal were not reviewed natively: the whole branch is too large for it.
- L12 (user): "And please use designer to reimagine the UI, propose 3 options to improve". Proposals only, in `design/simpler-streamstitch/`: `01-one-box.html`, `02-queue.html`, `03-two-threads.html`. None is implemented.
- L13 (user, asked which direction to build): "Queue + Two Threads combination".
- L14: T5: 37 library and 17 UI tests. A real update from GitHub on this Mac went from a fake 2025.01.01 to 2026.12.12 in 3.8 s, a cancel at 20% left no file, and a second update found nothing to do. Not tried on Windows or Linux.
- L15: The combination is drawn in `design/simpler-streamstitch/04-queue-of-threads.html`. Decisions in it that the user has not confirmed yet: "Save" starts at once in the usual quality while "Choose…" looks the link up first; two downloads run at a time; a failed row opens by itself with a likely fix.
- L16: The native review of the update commit alone approved it. Done from its suggestions: a yt-dlp that hangs is given up after 60 s, Windows retries the replacement for 5 s, and the reason a new copy does not run is logged. Left: the signature of the checksum list is not verified, and a killed app can leave a temporary file.
- L17 (user, on the combined board): "combinated UI looks great, lets implemen tit". Handed off: `04-queue-of-threads.html` is the chosen artboard, 01 to 03 are alternatives. The three choices of L15 are confirmed with it.
- L18: T6: 72 library tests. With the bundled tools and a local DASH link: lookup, usual pick, chosen 360p with English, audio only, already there, cancel, a 404 and a join with a padded header all behaved. yt-dlp keeps a file with the same name whatever its quality, so a chosen version is named with its height and language. Left: a playlist in which one video fails is reported as failed, although the others were saved; a cancelled download leaves its `.part` files.
- L19: The native review of the engine (with the update fixes of L16) approved it. Done from its suggestions: a join is made beside its final place and moved there when complete, so a stop or a failure never leaves half a file or loses the old one; sign-in words are matched as whole words; a playlist that fails says how many were saved; Cancel works while Windows retries. The window must not send a separate sound with a video that has its own.
- L20: T7: 50 window tests. Its pictures were compared with the board in both themes at 800x700 and 700x600. Kept differences: the status line also counts "looking up"; an open finished row has "Remove from the list"; update messages sit in a strip above the status line; an unknown size is shown as stripes; the browser picked in a failed row is for that row only; "Try again" on a folder joins all of it again.
- L21: T8: the old engine functions are gone; the tests that protect shared behaviour moved to the new ones. With the bundled tools and a slow local server, the window saved a DASH link and a plain file side by side while a third waited, reported a 404 without stopping the others, looked up and saved 360p with English, said "Already in" for a repeat, stopped a download, joined two files with a padded header, and joined a folder of two equal titles into two files. No process was left. The aarch64 dmg was built again, before L22, and its signature is valid. The real window opens; it could not be photographed or clicked, for lack of macOS permissions.
- L22: The window is too large for one native review, so the same final code was reviewed in three parts (logic, layout, tests and clean-up); all were approved. Done from the suggestions: at most four lookups at a time; two jobs that write to the same place never run together; a suggested name never replaces a file; the late answer of a dialog does not change a row that has started; a tighter cancel test. Left: the closed row's thin line gives its progress to screen readers as text only.
- L23: A last independent check found three serious bugs, all reproduced with the real yt-dlp and now fixed with tests. Two videos with one title were downloaded into one file, broken or mixed up and shown as saved: each row now has a folder of its own for unfinished files, `.streamstitch-*` beside the final place, and a name that belongs to another link of the list gets a number. Without ffmpeg a save was shown as done though nothing was joined: only a single file is asked for then, or the row says that ffmpeg is missing. A row whose browser is not installed, or whose folder refuses, could not be changed: both can be now.
- L24: Also fixed from it: a join takes the sound of the chosen audio file even when the video has its own (`-map`; v1.0.0 did not); a stop just as a lookup ends does not choose for the person; the line of ffmpeg that says why; a folder that cannot be read says so; the true extension in "Saves"; held lookups count as waiting; a double click removes one row; a search such as `ytsearch1:how to fold` is one row. This replaces "a cancelled download leaves its `.part` files" of L18: they are kept for a new try, and deleted with the row or when the app closes. A forced quit can leave the folder.
- L25: Lost from v1.0.0 on purpose, as on the board: typing a path (folders and files are picked in dialogs), and the Paste button (Cmd or Ctrl+V and the right-click menu paste). Left as found: after 2,000 log lines selected text can move; removing a row with the keyboard sends the next Tab to the links field; two videos of one playlist with the same title are one file, as in v1.0.0; a file from before with the same title counts as the same video.
- L26: The native review of L21 to L25 approved them. Done from its suggestions: a playlist counts the files that are there; the reason of a failed join is never a file name; searches with a dot are one row; quick removals work after the double click. Left: a link with the same title as a video of a playlist row counts as already there.
- L27: The core and the engine were reviewed natively in their final form, as one part. One finding had to be corrected, and was: MKV is now kept for single files too, and a file that the site has in another format is named as such in the row and the log. The review then approved.
- L28: The fix of L23 for equal titles left a gap: a very fast download could end before the app stopped it, and take the name of another video. Its own test failed 10 times in 56 under load. Now yt-dlp never writes to the final folder: each file is finished in the folder of its row, and `Place::put` moves it there without ever replacing one. 0 failures in 84 runs under load, and three rounds with the real yt-dlp gave the right bytes. A playlist is the exception: yt-dlp skips what is there and, with `-w`, replaces nothing.
- L29: Also from that review: joining a folder replaces no file that was there, "Try again" on a folder joins only what failed (this replaces the last point of L20), a header is repaired without reading the whole file into memory, and long titles are cut at 180 bytes. Left: unreadable folders inside a bilibili folder are skipped without a word; a crash can leave a `.streamstitch-*` folder.
- L30: The native review of L27 to L29 asked for one correction, done: a file from before the start counts as the same video for one link only. Added after it: a playlist that does not say its length is recognised, and every file of a link is moved.
- L31 (user, after trying the packaged app): "working great, so update readme.md, then push and merge and create the release v2.0.0". The packages of the other platforms are built and checked before the tag is made.
- L32: v2.0.0 was published on 2026-12-23. Cleaning up after it showed that yt-dlp, a PyInstaller file, unpacks itself into 73 MB of temporary files at each start and cannot delete them when it is killed: a stop, a file that is already there, a playlist and closing the app each left a folder. The user, asked whether to fix this and release it as 2.0.1: "Yes please". Now every program gets a temporary folder of its own (`Scratch` in `src/core/process.rs`), deleted after its end whatever the end was. Tried with the real yt-dlp in each of these cases. A forced quit of the app itself can still leave one.
