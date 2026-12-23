//! What every use of yt-dlp shares.

use std::ffi::OsString;

use serde_json::Value;

use crate::core::error::AppError;
use crate::core::tools::{is_bundled, Tools};

pub(super) fn add(args: &mut Vec<OsString>, new: &[&str]) {
    args.extend(new.iter().map(OsString::from));
}

pub(super) fn add_mp3(args: &mut Vec<OsString>) {
    add(args, &["-x", "--audio-format", "mp3"]);
}

/// `format` is `mp4`, `mkv` or `mp3`.
pub(super) fn add_usual_format(
    args: &mut Vec<OsString>,
    tools: &Tools,
    format: &str,
    max_height: Option<u32>,
) {
    if format == "mp3" {
        return add_mp3(args);
    }
    let limit = max_height.map(|height| format!("[height<={height}]"));
    let limit = limit.unwrap_or_default();
    let formats = if tools.ffmpeg.is_some() {
        format!("bv*{limit}+ba/b{limit}")
    } else {
        // One file that has the two. yt-dlp would download two, join nothing
        // and call it a success.
        format!("b{limit}")
    };
    add(args, &["-f", &formats]);
    add_container(args, tools, format);
}

/// `format` is `mp4` or `mkv`.
pub(super) fn add_container(args: &mut Vec<OsString>, tools: &Tools, format: &str) {
    // This is for two streams that are joined.
    add(args, &["--merge-output-format", format]);
    // A single file can go into an MKV whatever it is. An MP4 does not take
    // everything, so there `save` says what the file stayed.
    if format == "mkv" && tools.ffmpeg.is_some() {
        add(args, &["--remux-video", format]);
    }
}

pub(super) fn add_access(args: &mut Vec<OsString>, tools: &Tools, cookie_browser: Option<&str>) {
    if let Some(browser) = cookie_browser {
        add(args, &["--cookies-from-browser", browser]);
    }
    // yt-dlp finds the one in PATH by itself.
    if let Some(ffmpeg) = tools.ffmpeg.as_deref().filter(|f| is_bundled(f)) {
        args.extend(["--ffmpeg-location".into(), ffmpeg.into()]);
    }
}

pub(super) fn add_url(args: &mut Vec<OsString>, url: &str) {
    // The URL is never an option, even when it starts with `-`.
    add(args, &["--no-warnings", "--encoding", "utf-8", "--", url]);
}

/// The errors yt-dlp prints, to say why it failed.
#[derive(Default)]
pub(super) struct Errors(Vec<String>);

impl Errors {
    /// Takes a line of stderr.
    pub fn read(&mut self, line: &str) {
        if let Some(error) = line.strip_prefix("ERROR:") {
            self.0.push(error.trim().to_string());
        }
    }

    pub fn into_result(mut self, code: i32) -> Result<(), AppError> {
        if code == 0 {
            return Ok(());
        }
        if self.0.iter().any(|error| asks_to_sign_in(error)) {
            return Err(AppError::SignInNeeded);
        }
        Err(match self.0.pop() {
            Some(error) => AppError::Other(error),
            None => AppError::ProcessFailed(code, "yt-dlp exited with an error".to_string()),
        })
    }
}

fn asks_to_sign_in(error: &str) -> bool {
    // Not just "cookies": failing to read those of the browser is another error.
    const SIGNS: [&str; 7] = [
        "sign in",
        "log in",
        "login required",
        "--cookies",
        "registered users",
        "members-only",
        "private video",
    ];
    // Whole words: "blog in" is not "log in".
    let error = format!(" {}", error.to_lowercase());
    let starts_a_word = |at: usize| !error[..at].ends_with(char::is_alphanumeric);
    SIGNS
        .iter()
        .any(|sign| error.match_indices(sign).any(|(at, _)| starts_a_word(at)))
}

/// Reads JSON written by Python, which can hold half an emoji where a site cut
/// a text. `serde_json` refuses it.
pub(super) fn parse_json(json: &str) -> Option<Value> {
    serde_json::from_str(json)
        .or_else(|_| serde_json::from_str(&replace_lone_surrogates(json)))
        .ok()
}

/// yt-dlp gives some whole numbers as decimals.
pub(super) fn number(value: &Value) -> Option<u64> {
    value.as_f64().map(|number| number as u64)
}

pub(super) fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::to_string)
}

fn replace_lone_surrogates(json: &str) -> String {
    let unit = |at: usize| {
        let digits = json.get(at..at + 6)?.strip_prefix("\\u")?;
        u16::from_str_radix(digits, 16).ok()
    };
    let mut fixed = String::with_capacity(json.len());
    let mut done = 0;
    while let Some(found) = json[done..].find('\\') {
        let at = done + found;
        fixed.push_str(&json[done..at]);
        let length = match (unit(at), unit(at + 6)) {
            (Some(0xd800..=0xdbff), Some(0xdc00..=0xdfff)) => 12,
            (Some(_), _) => 6,
            (None, _) => 2,
        };
        let lone = length == 6 && matches!(unit(at), Some(0xd800..=0xdfff));
        let Some(escape) = json.get(at..at + length) else {
            // Not valid JSON.
            return String::new();
        };
        fixed.push_str(if lone { "\\ufffd" } else { escape });
        done = at + length;
    }
    fixed.push_str(&json[done..]);
    fixed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_half_emojis_are_replaced() {
        let parse = |json| parse_json(json).and_then(|v| v.as_str().map(str::to_string));
        assert_eq!(
            parse(r#""😀 \ud83d \ude00\ud83d \\ud83d éé\n""#).unwrap(),
            "😀 \u{fffd} \u{fffd}\u{fffd} \\ud83d éé\n"
        );
        for broken in [r#""\ud83d"#, r#""\ud83d\"#, r#""\ud83d\é"#, "NA", ""] {
            assert_eq!(parse(broken), None, "{broken}");
        }
    }
}
