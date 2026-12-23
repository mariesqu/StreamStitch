use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::core::error::AppError;
use crate::core::process::CancelToken;
use crate::core::version::Version;

/// Where the external tools are. A tool found in `PATH` is its bare name, a
/// bundled one is a full path.
#[derive(Clone, Default)]
pub struct Tools {
    pub ytdlp: Option<PathBuf>,
    pub ffmpeg: Option<PathBuf>,
}

impl Tools {
    pub fn find() -> Self {
        let exe = std::env::current_exe().ok();
        // The exe may be started through a symlink. Not on Windows, where this
        // gives a `\\?\` path that some tools cannot read.
        #[cfg(unix)]
        let exe = exe.map(|e| e.canonicalize().unwrap_or(e));
        let exe_dir = exe.as_deref().and_then(Path::parent);
        Self::find_in(exe_dir, std::env::var_os("PATH").as_deref())
    }

    fn find_in(exe_dir: Option<&Path>, path: Option<&OsStr>) -> Self {
        let mut bundled = Vec::new();
        if let Some(dir) = exe_dir {
            bundled.push(dir.join("bin")); // Windows
            if let Some(parent) = dir.parent() {
                bundled.push(parent.join("Resources/bin")); // macOS app
                bundled.push(parent.join("libexec/streamstitch/bin")); // deb, rpm, AppImage
            }
        }

        let find = |name: &str| {
            let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
            let in_bundle = bundled.iter().map(|d| d.join(&file)).find(|f| can_run(f));
            in_bundle.or_else(|| {
                let on_path = std::env::split_paths(path?).any(|d| can_run(&d.join(&file)));
                on_path.then(|| PathBuf::from(name))
            })
        };
        Self {
            ytdlp: find("yt-dlp"),
            ffmpeg: find("ffmpeg"),
        }
    }

    /// The newest yt-dlp that works: this one, or the copy in the folder for
    /// updates. Takes seconds, since both are asked for their version.
    pub fn newest_ytdlp(
        &self,
        updates: &Path,
        cancel: &CancelToken,
    ) -> Result<Option<(PathBuf, Version)>, AppError> {
        let copy = Some(updated_ytdlp(updates)).filter(|copy| can_run(copy));
        let mut newest: Option<(PathBuf, Version)> = None;
        for tool in self.ytdlp.clone().into_iter().chain(copy) {
            match Version::of(&tool, cancel) {
                Ok(version) if newest.as_ref().is_none_or(|(_, best)| version > *best) => {
                    newest = Some((tool, version));
                }
                Err(AppError::Cancelled) => return Err(AppError::Cancelled),
                Ok(_) | Err(_) => {}
            }
        }
        Ok(newest)
    }
}

/// Where updates go. Never the folder of the bundled tools, which is
/// `%LOCALAPPDATA%\StreamStitch\bin` with the Windows setup.exe.
pub fn updates_folder() -> Option<PathBuf> {
    Some(dirs::data_local_dir()?.join("StreamStitch").join("updates"))
}

pub(crate) fn updated_ytdlp(updates: &Path) -> PathBuf {
    updates.join(format!("yt-dlp{}", std::env::consts::EXE_SUFFIX))
}

pub(crate) fn is_bundled(tool: &Path) -> bool {
    tool.is_absolute()
}

fn can_run(file: &Path) -> bool {
    let Ok(meta) = file.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    meta.is_file()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn add_tool(dir: &Path, name: &str) -> PathBuf {
        fs::create_dir_all(dir).unwrap();
        let file = dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        fs::write(&file, "").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        }
        file
    }

    #[test]
    fn looks_in_the_bundle_first_then_in_path() {
        let tmp = tempfile::tempdir().unwrap();
        let exe_dir = tmp.path().join("app/bin");
        let on_path = tmp.path().join("system");
        let path = std::env::join_paths([tmp.path().join("empty"), on_path.clone()]).unwrap();
        let ffmpeg = || Tools::find_in(Some(&exe_dir), Some(&path)).ffmpeg;

        assert_eq!(ffmpeg(), None);

        // Added from the last place to the first: each one wins over the previous.
        add_tool(&on_path, "ffmpeg");
        assert_eq!(ffmpeg(), Some(PathBuf::from("ffmpeg")));
        for dir in [
            "app/libexec/streamstitch/bin",
            "app/Resources/bin",
            "app/bin/bin",
        ] {
            let file = add_tool(&tmp.path().join(dir), "ffmpeg");
            assert_eq!(ffmpeg(), Some(file));
        }
    }

    #[test]
    fn each_tool_is_looked_up_on_its_own() {
        let tmp = tempfile::tempdir().unwrap();
        let file = add_tool(&tmp.path().join("bin"), "yt-dlp");

        let tools = Tools::find_in(Some(tmp.path()), None);
        assert_eq!(tools.ytdlp, Some(file));
        assert_eq!(tools.ffmpeg, None);

        let tools = Tools::find_in(None, Some(tmp.path().join("bin").as_os_str()));
        assert_eq!(tools.ytdlp, Some(PathBuf::from("yt-dlp")));
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_cannot_be_run_is_skipped() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join("bin/yt-dlp")).unwrap();
        fs::write(tmp.path().join("bin/ffmpeg"), "").unwrap();

        let tools = Tools::find_in(Some(tmp.path()), Some(tmp.path().join("bin").as_os_str()));
        assert_eq!(tools.ytdlp, None);
        assert_eq!(tools.ffmpeg, None);
    }
}
