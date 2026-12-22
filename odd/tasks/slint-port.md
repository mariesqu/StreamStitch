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

## Tasks

- [x] T1 (S1, S3, S4): core and engine in the root crate, with tests. Worker.
- [x] T2 (S1, S3): Slint UI and its wiring, with headless tests. Inline.
- [x] T3 (S2, S4): packaging scripts, CI and release workflow. Worker. High risk (item 5).
- [x] T4 (S1, S5): remove Tauri and the web frontend, update the docs. Inline.
- [x] T5 (S6): the yt-dlp update button. Worker.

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
