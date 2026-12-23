use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{sync_channel, RecvTimeoutError, SyncSender};
use std::thread;
use std::time::Duration;

use sha2::{Digest, Sha256};
use tempfile::TempPath;
use ureq::tls::{RootCerts, TlsConfig};
use ureq::Agent;

use crate::core::error::AppError;
use crate::core::process::CancelToken;
use crate::core::tools::{updated_ytdlp, Tools};
use crate::core::version::Version;
use crate::engine::{Emit, Event};

/// The release pages of yt-dlp. Not GitHub's API, which allows few requests.
pub const YTDLP_RELEASES: &str = "https://github.com/yt-dlp/yt-dlp/releases";

/// The file of a release for this system. It includes Python.
const ASSET: &str = if cfg!(windows) {
    "yt-dlp.exe"
} else if cfg!(target_os = "macos") {
    "yt-dlp_macos"
} else {
    "yt-dlp_linux"
};
const CHECKSUMS: &str = "SHA2-256SUMS";
/// More than these files ever need. yt-dlp takes about 40 MB.
const MAX_CHECKSUMS: u64 = 1 << 20;
const MAX_FILE: u64 = 512 << 20;

/// How long the server may stay silent.
const TIMEOUT: Duration = Duration::from_secs(30);
/// How often a cancel is looked for.
const POLL: Duration = Duration::from_millis(50);

#[derive(Debug, Clone)]
pub struct UpdateOptions {
    /// `YTDLP_RELEASES`, except in tests.
    pub releases_url: String,
    /// Where the copy goes: see `tools::updates_folder`.
    pub folder: PathBuf,
}

/// The yt-dlp to use from now on.
#[derive(Debug)]
pub struct Update {
    pub ytdlp: PathBuf,
    pub version: Version,
    /// False when it was already the latest one.
    pub updated: bool,
}

/// Puts the latest yt-dlp in the folder for updates, unless the one in use is
/// as new. When this fails, what was there is still there.
pub fn update_ytdlp(
    tools: &Tools,
    options: &UpdateOptions,
    cancel: &CancelToken,
    emit: Emit,
) -> Result<Update, AppError> {
    let say = |line: String| emit(Event::Log(line));
    let url = &options.releases_url;
    let agent = agent(url);

    say("Looking for a newer yt-dlp...".into());
    let in_use = tools.newest_ytdlp(&options.folder, cancel)?;
    match &in_use {
        Some((_, version)) => say(format!("In use: {version}")),
        None => say("In use: none".into()),
    }
    let latest = latest_version(&agent, url, cancel)?;
    say(format!("Latest: {latest}"));
    if let Some((ytdlp, version)) = in_use.filter(|(_, version)| *version >= latest) {
        return Ok(Update {
            ytdlp,
            version,
            updated: false,
        });
    }

    say(format!("Downloading yt-dlp {latest}..."));
    let release = format!("{url}/download/{latest}");
    let mut sums = Vec::new();
    let sums_url = format!("{release}/{CHECKSUMS}");
    fetch(&agent, sums_url, MAX_CHECKSUMS, cancel, &mut |data, _| {
        sums.extend_from_slice(data);
        Ok(())
    })?;
    let expected = checksum(&String::from_utf8_lossy(&sums))
        .ok_or_else(|| AppError::Other(format!("The release has no checksum for {ASSET}.")))?;

    // Deleted when dropped, so also after an error or a cancel.
    std::fs::create_dir_all(&options.folder)?;
    let mut file = tempfile::Builder::new()
        .prefix(".yt-dlp-")
        .suffix(std::env::consts::EXE_SUFFIX) // Windows runs nothing else
        .tempfile_in(&options.folder)?;
    let mut hash = Sha256::new();
    let mut received = 0;
    let mut shown = None;
    let file_url = format!("{release}/{ASSET}");
    fetch(&agent, file_url, MAX_FILE, cancel, &mut |data, total| {
        file.write_all(data)?;
        hash.update(data);
        received += data.len() as u64;
        let percent = total.map(|total| received * 100 / total.max(1));
        if let Some(percent) = percent.filter(|_| percent != shown) {
            emit(Event::UpdateProgress {
                percent: percent as f64,
            });
            shown = Some(percent);
        }
        Ok(())
    })?;

    say("Checking the new yt-dlp...".into());
    if hash.finalize()[..] != expected {
        return Err(AppError::Other(
            "The downloaded yt-dlp is damaged: its checksum is wrong.".into(),
        ));
    }
    file.as_file().sync_all()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let executable = std::fs::Permissions::from_mode(0o755);
        file.as_file().set_permissions(executable)?;
    }
    // Closed: an open file cannot be run.
    let file = file.into_temp_path();
    check_version(&file, &latest, cancel, emit)?;
    if cancel.is_cancelled() {
        return Err(AppError::Cancelled);
    }
    let ytdlp = updated_ytdlp(&options.folder);
    replace(file, &ytdlp, cancel)?;
    Ok(Update {
        ytdlp,
        version: latest,
        updated: true,
    })
}

fn agent(url: &str) -> Agent {
    let mut config = Agent::config_builder()
        .https_only(true)
        .timeout_resolve(Some(TIMEOUT))
        .timeout_connect(Some(TIMEOUT))
        .timeout_per_read(Some(TIMEOUT))
        .timeout_per_write(Some(TIMEOUT))
        .tls_config(
            TlsConfig::builder()
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        );
    // The server of the tests.
    if url.starts_with("http://127.0.0.1:") {
        config = config.https_only(false).proxy(None);
    }
    config.build().into()
}

/// Reads it from where the page of the latest release redirects to.
fn latest_version(agent: &Agent, url: &str, cancel: &CancelToken) -> Result<Version, AppError> {
    let agent = agent.clone();
    let url = format!("{url}/latest");
    let mut location = None;
    on_a_thread(
        cancel,
        move |sender| {
            let request = agent.get(&url).config().max_redirects(0);
            // Without this, the redirect itself is an error.
            let request = request.max_redirects_will_error(false).build();
            let response = request.call().map_err(|e| cannot_get(&url, e))?;
            let location = response.headers().get("location");
            let _ = sender.send(Ok(location.and_then(|l| Some(l.to_str().ok()?.to_string()))));
            Ok(())
        },
        &mut |found| {
            location = found;
            Ok(())
        },
    )?;
    location
        .as_deref()
        .and_then(|location| Version::parse(location.rsplit_once("/tag/")?.1))
        .ok_or_else(|| AppError::Other("The latest yt-dlp release has no usable version.".into()))
}

/// Takes a piece of a file, and the size of the whole file if known.
type OnData<'a> = &'a mut dyn FnMut(&[u8], Option<u64>) -> Result<(), AppError>;

/// Passes what the server sends to `on_data`.
fn fetch(
    agent: &Agent,
    url: String,
    limit: u64,
    cancel: &CancelToken,
    on_data: OnData,
) -> Result<(), AppError> {
    let agent = agent.clone();
    on_a_thread(
        cancel,
        move |sender| {
            let mut response = agent.get(&url).call().map_err(|e| cannot_get(&url, e))?;
            let total = response.body().content_length();
            let body = response.body_mut();
            let mut reader = body.with_config().limit(limit).reader();
            let mut buffer = vec![0; 64 * 1024];
            loop {
                let count = match reader.read(&mut buffer) {
                    Ok(0) => return Ok(()),
                    Ok(count) => count,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => return Err(cannot_get(&url, e)),
                };
                if sender.send(Ok((buffer[..count].to_vec(), total))).is_err() {
                    return Ok(()); // cancelled
                }
            }
        },
        &mut |(data, total): (Vec<u8>, _)| on_data(&data, total),
    )
}

fn cannot_get(url: &str, e: impl std::fmt::Display) -> AppError {
    AppError::Other(format!("Could not get {url}: {e}"))
}

/// Runs `work` on a thread of its own and passes on what it sends, so that a
/// cancel does not wait for the network. The thread then ends by itself,
/// when its next piece has nowhere to go or the server stays silent.
fn on_a_thread<T: Send + 'static>(
    cancel: &CancelToken,
    work: impl FnOnce(&SyncSender<Result<T, AppError>>) -> Result<(), AppError> + Send + 'static,
    on_item: &mut dyn FnMut(T) -> Result<(), AppError>,
) -> Result<(), AppError> {
    // Few places: the network waits for the disk, not the memory.
    let (sender, items) = sync_channel(4);
    thread::spawn(move || {
        if let Err(e) = work(&sender) {
            let _ = sender.send(Err(e));
        }
    });
    loop {
        if cancel.is_cancelled() {
            return Err(AppError::Cancelled);
        }
        match items.recv_timeout(POLL) {
            Ok(item) => on_item(item?)?,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}

/// Finds the line `<SHA-256>  <ASSET>`.
fn checksum(sums: &str) -> Option<[u8; 32]> {
    let digits = sums.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        let digits = words.next()?;
        (words.next()? == ASSET).then_some(digits)
    })?;
    if digits.len() != 64 || !digits.is_ascii() {
        return None;
    }
    let mut sum = [0; 32];
    for (i, byte) in sum.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&digits[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(sum)
}

/// Windows does not replace a program that is running, such as the old copy
/// in the check at the start, or one that is being scanned: try for a while.
fn replace(mut file: TempPath, target: &Path, cancel: &CancelToken) -> Result<(), AppError> {
    let mut tries = 0;
    while let Err(e) = file.persist(target) {
        if !cfg!(windows) || e.error.kind() != io::ErrorKind::PermissionDenied {
            return Err(e.error.into());
        }
        if tries == 100 {
            return Err(AppError::Other(
                "yt-dlp is in use. Try again when nothing is downloading.".into(),
            ));
        }
        if cancel.is_cancelled() {
            return Err(AppError::Cancelled);
        }
        tries += 1;
        file = e.path;
        thread::sleep(POLL);
    }
    Ok(())
}

fn check_version(
    file: &Path,
    expected: &Version,
    cancel: &CancelToken,
    emit: Emit,
) -> Result<(), AppError> {
    let mut tries = 0;
    let found = loop {
        match Version::of(file, cancel) {
            // On Linux, for the moment in which another thread starts a
            // program, that program holds our file open for writing.
            Err(AppError::Io(e)) if e.kind() == io::ErrorKind::ExecutableFileBusy && tries < 20 => {
                tries += 1;
                thread::sleep(POLL);
            }
            found => break found,
        }
    };
    match found {
        Ok(version) if version == *expected => Ok(()),
        Ok(version) => Err(AppError::Other(format!(
            "The downloaded yt-dlp is version {version}, not {expected}."
        ))),
        Err(AppError::Cancelled) => Err(AppError::Cancelled),
        Err(e) => {
            emit(Event::Log(e.to_string()));
            Err(AppError::Other(
                "The downloaded yt-dlp does not work here.".into(),
            ))
        }
    }
}
