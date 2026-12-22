use std::cmp::Ordering;
use std::fmt;
use std::path::Path;
use std::time::Duration;

use crate::core::error::AppError;
use crate::core::process::{self, CancelToken, Source};

/// How long a program may take to say its version. The first start of yt-dlp
/// can take many seconds, while the system scans it.
const ANSWER: Duration = Duration::from_secs(60);

/// A yt-dlp version such as `2026.12.12`, sometimes with a fourth part. It is
/// made of digits and dots only, so it is safe in a URL or a path.
#[derive(Debug, Clone)]
pub struct Version {
    text: String,
    parts: Vec<u32>,
}

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let number = |part: &str| {
            // `parse` alone would take a sign.
            let digits = part.bytes().all(|byte| byte.is_ascii_digit());
            part.parse().ok().filter(|_| digits)
        };
        Some(Self {
            text: text.into(),
            parts: text.split('.').map(number).collect::<Option<_>>()?,
        })
    }

    /// Asks a program for its version.
    pub(crate) fn of(program: &Path, cancel: &CancelToken) -> Result<Self, AppError> {
        Self::of_within(ANSWER, program, cancel)
    }

    fn of_within(limit: Duration, program: &Path, cancel: &CancelToken) -> Result<Self, AppError> {
        let mut first_line = None;
        let code = process::run_within(
            Some(limit),
            program,
            &["--version".into()],
            cancel,
            &mut |source, line| {
                if source == Source::Stdout {
                    first_line.get_or_insert(line);
                }
            },
        )?;
        let version = first_line.and_then(|line| Self::parse(line.trim()));
        version.filter(|_| code == 0).ok_or_else(|| {
            let program = program.display();
            AppError::Other(format!("'{program}' did not give its version."))
        })
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

// As numbers: `2026.2.4` and `2026.02.04` are the same version.
impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.parts.cmp(&other.parts)
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Version {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Version {}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert!(version("2026.12.2") < version("2026.12.12"));
        assert!(version("2025.12.31") < version("2026.1.1"));
        assert!(version("2026.12.12") < version("2026.12.12.1"));
        assert!(version("2026.12.12.232843") < version("2026.12.13"));
        assert_eq!(version("2026.02.04"), version("2026.2.4"));
        assert_eq!(version("2026.02.04").to_string(), "2026.02.04");
    }

    #[test]
    fn only_digits_and_dots_are_accepted() {
        for text in [
            "",
            ".",
            "..",
            "2026..12",
            "2026.12.",
            ".2026.12",
            "v2026.12.12",
            "2026.12.12/../../x",
            "2026.12.12?x",
            "2026.12.+1",
            "2026.12.-1",
            "2026 .12",
            "2026.12.12\n",
            "2026.12.99999999999",
            "2026.12.\u{661}",
        ] {
            assert!(Version::parse(text).is_none(), "{text:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_hangs_is_given_up() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("yt-dlp");
        std::fs::write(&file, "#!/bin/sh\nsleep 60\n").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        let start = std::time::Instant::now();
        let limit = Duration::from_millis(300);
        let answer = Version::of_within(limit, &file, &CancelToken::default());
        assert!(answer
            .unwrap_err()
            .to_string()
            .ends_with("does not answer."));
        assert!(start.elapsed() < Duration::from_secs(10));
    }
}
