//! Sizes, times, qualities and names as the window shows them.

use std::path::Path;

use streamstitch::core::error::AppError;
use streamstitch::engine::Container;

/// A usual quality and format, one entry of the select in the top bar.
pub struct Usual {
    /// As in the settings file.
    pub key: &'static str,
    pub label: &'static str,
    pub max_height: Option<u32>,
    pub container: Container,
}

const fn usual(
    key: &'static str,
    label: &'static str,
    max_height: Option<u32>,
    container: Container,
) -> Usual {
    Usual {
        key,
        label,
        max_height,
        container,
    }
}

pub const USUALS: [Usual; 9] = [
    usual("best-mp4", "Best, MP4", None, Container::Mp4),
    usual("1080-mp4", "1080p, MP4", Some(1080), Container::Mp4),
    usual("720-mp4", "720p, MP4", Some(720), Container::Mp4),
    usual("480-mp4", "480p, MP4", Some(480), Container::Mp4),
    usual("best-mkv", "Best, MKV", None, Container::Mkv),
    usual("1080-mkv", "1080p, MKV", Some(1080), Container::Mkv),
    usual("720-mkv", "720p, MKV", Some(720), Container::Mkv),
    usual("480-mkv", "480p, MKV", Some(480), Container::Mkv),
    usual("mp3", "Audio, MP3", None, Container::Mp3),
];

/// yt-dlp takes the names in lower case.
pub const BROWSERS: [&str; 5] = ["Firefox", "Chrome", "Edge", "Brave", "Opera"];

pub fn container_name(container: Container) -> &'static str {
    match container {
        Container::Mp4 => "MP4",
        Container::Mkv => "MKV",
        Container::Mp3 => "MP3",
    }
}

const KB: f64 = 1024.0;
const MB: f64 = KB * 1024.0;
const GB: f64 = MB * 1024.0;

/// Such as "118 MB". A megabyte has 1024 × 1024 bytes, as in v1.0.0.
pub fn size(bytes: u64) -> String {
    let (unit, name) = unit(bytes);
    format!("{} {name}", amount(bytes, unit))
}

/// Such as "73 of 118 MB".
pub fn size_of(received: u64, total: u64) -> String {
    let (unit, name) = unit(total);
    let received = received.min(total);
    format!(
        "{} of {} {name}",
        amount(received, unit),
        amount(total, unit)
    )
}

fn unit(bytes: u64) -> (f64, &'static str) {
    let bytes = bytes as f64;
    // Below a tenth of a megabyte, "0.0 MB" would say nothing.
    if bytes >= GB {
        (GB, "GB")
    } else if bytes >= MB / 10.0 || bytes == 0.0 {
        (MB, "MB")
    } else {
        (KB, "KB")
    }
}

fn amount(bytes: u64, unit: f64) -> String {
    let amount = bytes as f64 / unit;
    if !(0.05..9.95).contains(&amount) {
        format!("{amount:.0}")
    } else {
        format!("{amount:.1}")
    }
}

/// Such as "12 min 40 s".
pub fn time(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match (hours, minutes) {
        (0, 0) => format!("{seconds} s"),
        (0, _) => format!("{minutes} min {seconds} s"),
        _ => format!("{hours} h {minutes} min"),
    }
}

/// The name of a language code such as `en` or `pt-BR`, or the code itself.
pub fn language(code: &str) -> String {
    let mut parts = code.split(['-', '_']);
    let name = match parts.next().unwrap_or_default().to_lowercase().as_str() {
        "ar" | "ara" => "Arabic",
        "bg" => "Bulgarian",
        "bn" => "Bengali",
        "ca" => "Catalan",
        "cs" => "Czech",
        "da" => "Danish",
        "de" | "deu" => "German",
        "el" => "Greek",
        "en" | "eng" => "English",
        "es" | "spa" => "Spanish",
        "et" => "Estonian",
        "fa" => "Persian",
        "fi" => "Finnish",
        "fr" | "fra" => "French",
        "he" | "iw" => "Hebrew",
        "hi" | "hin" => "Hindi",
        "hr" => "Croatian",
        "hu" => "Hungarian",
        "id" => "Indonesian",
        "it" | "ita" => "Italian",
        "ja" | "jpn" => "Japanese",
        "ko" | "kor" => "Korean",
        "lt" => "Lithuanian",
        "lv" => "Latvian",
        "ms" => "Malay",
        "nl" => "Dutch",
        "no" | "nb" => "Norwegian",
        "pl" => "Polish",
        "pt" | "por" => "Portuguese",
        "ro" => "Romanian",
        "ru" | "rus" => "Russian",
        "sk" => "Slovak",
        "sl" => "Slovenian",
        "sr" => "Serbian",
        "sv" => "Swedish",
        "ta" => "Tamil",
        "te" => "Telugu",
        "th" => "Thai",
        "tr" => "Turkish",
        "uk" => "Ukrainian",
        "ur" => "Urdu",
        "vi" => "Vietnamese",
        "zh" | "zho" => "Chinese",
        _ => return code.into(),
    };
    // Two tracks may differ in the region only.
    match parts.next() {
        Some(region) if !region.eq_ignore_ascii_case("orig") => format!("{name} ({region})"),
        _ => name.into(),
    }
}

/// The last part of a path, or all of it when it has none.
pub fn name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

/// The links in what was typed or pasted. Text that has none is one thing,
/// such as `ytsearch1:how to fold a map`.
pub fn links(text: &str) -> Vec<&str> {
    let is_link = |word: &str| word.contains("://") || word.contains('.');
    // Such as `ytsearch1:`.
    let is_search = |word: &str| word.contains(':') && !word.contains("://");
    let mut words = text.split_whitespace();
    if !words.clone().next().is_some_and(is_search) && words.any(is_link) {
        text.split_whitespace().collect()
    } else {
        Some(text.trim())
            .filter(|text| !text.is_empty())
            .into_iter()
            .collect()
    }
}

/// What went wrong, for a person.
pub fn problem(error: &AppError) -> String {
    match error {
        AppError::YtDlpNotFound => "yt-dlp is missing. Update yt-dlp to get it.".into(),
        AppError::FfmpegNotFound => {
            "ffmpeg is missing, and it is what joins video and audio. Install StreamStitch again, or install ffmpeg."
                .into()
        }
        AppError::ProcessFailed(_, reason) => format!("{reason}. The log may say why."),
        AppError::FileNotFound(path) => format!("This is not there any more: {path}"),
        AppError::Io(e) => format!("The system said: {e}"),
        AppError::Other(text) if text.contains("cookies database") => {
            "The sign-in of that browser could not be read. Choose the browser you use, or None."
                .into()
        }
        AppError::Cancelled | AppError::SignInNeeded | AppError::Other(_) => error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_are_told_from_a_search() {
        assert_eq!(links(" https://a/1\tb.com/2 "), ["https://a/1", "b.com/2"]);
        assert_eq!(links(" ytsearch1:how to fold "), ["ytsearch1:how to fold"]);
        assert_eq!(links("ytsearch1:node.js talk"), ["ytsearch1:node.js talk"]);
        assert!(links("  ").is_empty());
    }

    #[test]
    fn sizes_are_short() {
        let mb = 1 << 20;
        assert_eq!(size(0), "0 MB");
        assert_eq!(size(700), "0.7 KB");
        assert_eq!(size(40 << 10), "40 KB");
        assert_eq!(size(mb / 2), "0.5 MB");
        assert_eq!(size(118 * mb), "118 MB");
        assert_eq!(size(1434 * mb), "1.4 GB");
        assert_eq!(size_of(73 * mb, 118 * mb), "73 of 118 MB");
        assert_eq!(size_of(mb / 100, 118 * mb), "0 of 118 MB");
        assert_eq!(size_of(200 * mb, 1434 * mb), "0.2 of 1.4 GB");
        // The site's figure was an estimate.
        assert_eq!(size_of(12 * mb, 11 * mb), "11 of 11 MB");
    }

    #[test]
    fn times_are_short() {
        assert_eq!(time(4), "4 s");
        assert_eq!(time(760), "12 min 40 s");
        assert_eq!(time(3780), "1 h 3 min");
    }

    #[test]
    fn languages_have_names() {
        assert_eq!(language("en"), "English");
        assert_eq!(language("en-US"), "English (US)");
        assert_eq!(language("en-orig"), "English");
        assert_eq!(language("zh-Hans"), "Chinese (Hans)");
        assert_eq!(language("spa"), "Spanish");
        assert_eq!(language("tlh"), "tlh");
    }

    #[test]
    fn the_usual_ones_are_those_of_v1() {
        let has = |max_height, container| {
            let same = |u: &&Usual| u.max_height == max_height && u.container == container;
            USUALS.iter().filter(same).count() == 1
        };
        for container in [Container::Mp4, Container::Mkv] {
            for height in [None, Some(1080), Some(720), Some(480)] {
                assert!(has(height, container));
            }
        }
        assert!(has(None, Container::Mp3));
    }
}
