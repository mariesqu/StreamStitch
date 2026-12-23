//! `save`, `look_up`, `join` and `join_folder`.

use super::*;

const URL: &str = "https://example.com/v";

const STREAM_TEMPLATE: &str = concat!(
    "download:[streamstitch:stream] ",
    r#"{"progress":%(progress.{status,downloaded_bytes,total_bytes,total_bytes_estimate,eta})j,"#,
    r#""info":%(info.{vcodec,acodec})j}"#
);

#[derive(Default)]
struct Jobs(Mutex<Vec<JobEvent>>);

impl Jobs {
    fn push(&self, event: JobEvent) {
        self.0.lock().unwrap().push(event);
    }

    fn all(&self) -> Vec<JobEvent> {
        self.0.lock().unwrap().clone()
    }

    fn logs(&self) -> Vec<String> {
        let text = |event| match event {
            JobEvent::Log(line) => Some(line),
            _ => None,
        };
        self.all().into_iter().filter_map(text).collect()
    }

    fn without_logs(&self) -> Vec<JobEvent> {
        let mut events = self.all();
        events.retain(|event| !matches!(event, JobEvent::Log(_)));
        events
    }
}

/// In a place of its own.
fn save(
    tools: &Tools,
    options: &SaveOptions,
    cancel: &CancelToken,
    emit: EmitJob,
) -> Result<Saved, AppError> {
    crate::engine::save(tools, options, &Place::default(), cancel, emit)
}

fn save_options(container: Container, pick: Pick) -> SaveOptions {
    SaveOptions {
        url: URL.into(),
        folder: std::env::temp_dir(),
        container,
        pick,
        cookie_browser: None,
    }
}

fn usual(max_height: Option<u32>) -> Pick {
    Pick::Usual { max_height }
}

fn chosen(video: Option<&str>, audio: Option<&str>) -> Pick {
    Pick::Chosen {
        video: video.map(Into::into),
        audio: audio.map(Into::into),
    }
}

/// Runs `save` with a yt-dlp that prints `output`. `DIR` in it is the folder
/// of the script, where `out` is the one to save in.
fn save_with(output: &str) -> (TempDir, Result<Saved, AppError>, Jobs) {
    let tmp = tempfile::tempdir().unwrap();
    let body = output.replace("DIR", tmp.path().to_str().unwrap());
    let tool = script(tmp.path(), "yt-dlp", &body);
    let events = Jobs::default();
    let mut options = save_options(Container::Mp4, usual(None));
    options.folder = tmp.path().join("out");
    let result = save(&ytdlp(tool), &options, &CancelToken::default(), &|e| {
        events.push(e)
    });
    (tmp, result, events)
}

/// The arguments between the output template and the URL, without the ones
/// that are always there.
fn save_args(options: &SaveOptions, ffmpeg: Option<PathBuf>) -> Vec<String> {
    let tmp = tempfile::tempdir().unwrap();
    let tool = script(tmp.path(), "yt-dlp", RECORD_ARGS);
    let tools = Tools {
        ytdlp: Some(tool.clone()),
        ffmpeg: ffmpeg.or(Some("ffmpeg".into())),
    };
    // The script saves nothing, which is an error.
    save(&tools, options, &CancelToken::default(), &|_| ()).unwrap_err();

    let args = args_of(&tool);
    let name = match options.pick {
        Pick::Usual { .. } => "%(title).180B.%(ext)s",
        Pick::Chosen { .. } => "%(title).180B%(height& {}p|)s%(language& {}|)s.%(ext)s",
    };
    let home = format!("home:{}/.streamstitch-", options.folder.display());
    assert_eq!(args[0], "-P");
    assert!(args[1].starts_with(&home), "{}", args[1]);
    assert_eq!(args[2..4], ["-o", name]);
    let tail = [
        "--no-simulate",
        "--no-quiet",
        "--progress-template",
        STREAM_TEMPLATE,
        "--progress-template",
        "postprocess:[streamstitch:step] %(progress.{postprocessor,status})j",
        "--print",
        "before_dl:[streamstitch:title] %(.{title,height,language,filename,playlist_count,playlist_index})j",
        "--print",
        "after_move:[streamstitch:file] %(filepath)j",
        "--no-playlist",
        "--progress",
        "--newline",
        "--no-warnings",
        "--encoding",
        "utf-8",
        "--",
        options.url.as_str(),
    ];
    let middle = args.len() - tail.len();
    assert_eq!(args[middle..], tail);
    args[4..middle].to_vec()
}

// ---- save ----

#[test]
fn the_usual_pick_asks_for_the_best_up_to_a_height() {
    let args = |container, height| save_args(&save_options(container, usual(height)), None);
    assert_eq!(
        args(Container::Mp4, None),
        ["-f", "bv*+ba/b", "--merge-output-format", "mp4"]
    );
    let limited = "bv*[height<=1080]+ba/b[height<=1080]";
    assert_eq!(
        args(Container::Mkv, Some(1080)),
        [
            "-f",
            limited,
            "--merge-output-format",
            "mkv",
            "--remux-video",
            "mkv"
        ]
    );
    let mp3 = ["-x", "--audio-format", "mp3"];
    assert_eq!(args(Container::Mp3, None), mp3);

    let mut options = save_options(Container::Mp3, usual(None));
    options.cookie_browser = Some("firefox".into());
    // Not read as an option: see the `--` in `save_args`.
    options.url = "-U".into();
    assert_eq!(
        save_args(&options, None)[3..],
        ["--cookies-from-browser", "firefox"]
    );
}

#[test]
fn only_a_bundled_ffmpeg_is_given_to_ytdlp() {
    let options = save_options(Container::Mp3, usual(None));
    assert_eq!(
        save_args(&options, Some("/app/bin/ffmpeg".into()))[3..],
        ["--ffmpeg-location", "/app/bin/ffmpeg"]
    );
    // Found in PATH.
    assert_eq!(save_args(&options, Some("ffmpeg".into())).len(), 3);
}

#[test]
fn every_line_is_logged_whatever_its_end_or_encoding() {
    let (_tmp, _, events) =
        save_with(r"printf 'windows line\r\n'; printf 'caf\351 ok\n'; printf 'last'");
    assert_eq!(
        events.logs()[1..],
        ["windows line", "caf\u{fffd} ok", "last"]
    );
}

#[test]
fn children_get_no_input() {
    let (_tmp, _, events) = save_with("cat; echo end");
    assert_eq!(events.logs()[1..], ["end"]);
}

#[test]
fn a_failure_without_a_reason_gives_the_exit_code() {
    let (_tmp, result, _) = save_with("exit 7");
    assert_eq!(
        result.unwrap_err().to_string(),
        "Process failed with exit code 7: yt-dlp exited with an error"
    );
}

#[test]
fn a_chosen_pick_asks_for_these_formats() {
    let args = |container, pick| save_args(&save_options(container, pick), None);
    assert_eq!(
        args(Container::Mkv, chosen(Some("137"), Some("140-1"))),
        [
            "-f",
            "137+140-1",
            "--merge-output-format",
            "mkv",
            "--remux-video",
            "mkv"
        ]
    );
    assert_eq!(
        args(Container::Mp4, chosen(Some("18"), None)),
        ["-f", "18", "--merge-output-format", "mp4"]
    );
    // Audio only is an MP3, whatever the container.
    let mp3 = ["-f", "140", "-x", "--audio-format", "mp3"];
    assert_eq!(args(Container::Mkv, chosen(None, Some("140"))), mp3);
    // An MP3 does not need the video.
    assert_eq!(args(Container::Mp3, chosen(Some("137"), Some("140"))), mp3);
}

#[test]
fn an_id_is_never_read_as_an_option() {
    let options = save_options(Container::Mp4, chosen(Some("--exec"), Some("-U")));
    // The value of `-f`, which takes the next argument whatever it is.
    assert_eq!(save_args(&options, None)[..2], ["-f", "--exec+-U"]);
}

#[test]
fn nothing_chosen_is_an_error() {
    let tmp = tempfile::tempdir().unwrap();
    let tool = script(tmp.path(), "yt-dlp", RECORD_ARGS);
    let options = save_options(Container::Mp4, chosen(None, None));
    let cancel = CancelToken::default();
    let err = save(&ytdlp(tool.clone()), &options, &cancel, &|_| ()).unwrap_err();
    assert_eq!(err.to_string(), "Choose a video or a sound first.");
    assert!(!beside(&tool, "args").exists());
}

/// Saves "Same" as its arguments say. The link `slow` waits for a file `go`.
const SAME: &str = r#"dir=$(dirname "$0"); for url; do :; done
file="${2#home:}/Same.mp4"
echo "[streamstitch:title] {\"title\": \"Same\", \"filename\": \"$file\"}"
echo "$url" >> "$dir/started"
echo "$url" > "$file.part"
while [ "$url" = slow ] && [ ! -e "$dir/go" ]; do sleep 0.02; done
mv "$file.part" "$file"
echo "[streamstitch:file] \"$file\"""#;

#[test]
fn videos_with_one_title_never_share_a_file() {
    let (tmp, tool) = setup("yt-dlp", SAME);
    let out = tmp.path().join("out");
    let list = Place::default();
    let save = |url: &str| {
        let mut options = save_options(Container::Mp4, usual(None));
        (options.url, options.folder) = (url.into(), out.clone());
        let (cancel, place) = (CancelToken::default(), list.beside());
        crate::engine::save(&ytdlp(tool.clone()), &options, &place, &cancel, &|_| ()).unwrap()
    };
    let read = |name: &str| fs::read_to_string(out.join(name)).unwrap();
    std::thread::scope(|scope| {
        let slow = scope.spawn(|| save("slow"));
        let start = Instant::now();
        while !tmp.path().join("started").exists() {
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(10));
        }
        // These end at once, while the first one still runs.
        let fast: Vec<_> = ["a", "b", "c"]
            .map(|url| (url, scope.spawn(move || save(url))))
            .into_iter()
            .map(|(url, thread)| (url, thread.join().unwrap()))
            .collect();
        fs::write(tmp.path().join("go"), "").unwrap();
        let slow = slow.join().unwrap();
        assert_eq!(slow.path, out.join("Same (4).mp4"));
        assert_eq!(read("Same (4).mp4").trim(), "slow");
        for (url, saved) in fast {
            assert!(!saved.already_there);
            assert_eq!(fs::read_to_string(&saved.path).unwrap().trim(), url);
            // The same link again finds its own file.
            let again = save(url);
            assert!(again.already_there);
            assert_eq!(again.path, saved.path);
        }
    });
    // Nothing unfinished is left.
    assert_eq!(fs::read_dir(&out).unwrap().count(), 4);
}

#[test]
fn a_playlist_of_unknown_length_is_one_too() {
    let (_tmp, result, _) = save_with(
        r#"echo '[streamstitch:title] {"title": "One", "filename": "/x/One.mp4", "playlist_index": 1}'
[ "$3" = -P ] || sleep 60
echo 1 > "${2#home:}/One.mp4"; echo "[streamstitch:file] \"${2#home:}/One.mp4\"""#,
    );
    assert_eq!(result.unwrap().files, 1);
}

#[test]
fn every_file_of_a_link_is_moved() {
    // Should a site give several without calling it a playlist.
    let (tmp, result, _) = save_with(
        r#"for n in a b; do echo $n > "${2#home:}/$n.mp4"; echo "[streamstitch:file] \"${2#home:}/$n.mp4\""; done"#,
    );
    let out = tmp.path().join("out");
    assert_eq!(result.unwrap().path, out.join("b.mp4"));
    assert_eq!(fs::read_to_string(out.join("a.mp4")).unwrap().trim(), "a");
}

#[test]
fn a_playlist_is_saved_by_ytdlp_itself() {
    let (tmp, tool) = setup(
        "yt-dlp",
        r#"dir=$(dirname "$0"); printf '%s\n' "$@" > "$0.args"; echo x >> "$dir/runs"
echo '[streamstitch:title] {"title": "One", "filename": "/x/One.mp4", "playlist_count": 2}'
[ "$3" = -P ] || sleep 60
for name in One Two; do echo "$name" > "${2#home:}/$name.mp4"; echo "[streamstitch:file] \"${2#home:}/$name.mp4\""; done"#,
    );
    let mut options = save_options(Container::Mp4, usual(None));
    options.folder = tmp.path().join("out");
    let events = Jobs::default();
    let cancel = CancelToken::default();
    let saved = save(&ytdlp(tool.clone()), &options, &cancel, &|e| events.push(e)).unwrap();
    assert_eq!(
        (saved.files, saved.path),
        (2, options.folder.join("Two.mp4"))
    );
    let args = args_of(&tool);
    assert_eq!(args[1], format!("home:{}", options.folder.display()));
    assert!(args[3].starts_with("temp:.streamstitch-"));
    assert_eq!(args[4], "-w");
    assert_eq!(events.without_logs().len(), 1);
}

#[test]
fn a_percent_sign_in_the_folder_is_kept() {
    let (tmp, tool) = setup("yt-dlp", RECORD_ARGS);
    let mut options = save_options(Container::Mp4, usual(None));
    options.folder = tmp.path().join("100%(title)s");
    save(
        &ytdlp(tool.clone()),
        &options,
        &CancelToken::default(),
        &|_| (),
    )
    .unwrap_err();
    // yt-dlp does not read this one as a template.
    let home = format!("home:{}/.streamstitch-", options.folder.display());
    assert!(args_of(&tool)[1].starts_with(&home));
}

#[test]
fn a_file_that_stays_in_another_format_is_told() {
    let (_tmp, _, events) =
        save_with(r#"touch DIR/v.webm; echo '[streamstitch:file] "DIR/v.webm"'"#);
    let last = events.logs().pop().unwrap();
    assert_eq!(
        last,
        "The site has this as WEBM, not MP4. It was kept as it is."
    );
    let (_tmp, _, events) = save_with(r#"touch DIR/v.mp4; echo '[streamstitch:file] "DIR/v.mp4"'"#);
    assert!(!events
        .logs()
        .iter()
        .any(|line| line.contains("The site has")));
}

#[test]
fn a_playlist_is_saved_even_when_one_file_is_gone() {
    let (tmp, result, _) = save_with(
        r#"touch DIR/b.mp4; echo '[streamstitch:file] "DIR/a.mp4"'; echo '[streamstitch:file] "DIR/b.mp4"'"#,
    );
    let saved = result.unwrap();
    assert_eq!((saved.path, saved.files), (tmp.path().join("out/b.mp4"), 1));
}

#[test]
fn a_file_that_was_not_made_is_an_error() {
    let (_tmp, result, _) = save_with(r#"echo '[streamstitch:file] "/nowhere/v.mp4"'"#);
    assert_eq!(
        result.unwrap_err().to_string(),
        "yt-dlp did not save any file."
    );
}

#[test]
fn without_ffmpeg_only_a_single_file_is_asked_for() {
    let (_tmp, tool) = setup("yt-dlp", RECORD_ARGS);
    let tools = Tools {
        ytdlp: Some(tool.clone()),
        ffmpeg: None,
    };
    let cancel = CancelToken::default();
    let try_to = |container, pick| save(&tools, &save_options(container, pick), &cancel, &|_| ());
    for (container, pick) in [
        (Container::Mp3, usual(None)),
        (Container::Mp4, chosen(Some("1"), Some("2"))),
        (Container::Mp4, chosen(None, Some("2"))),
    ] {
        let err = try_to(container, pick).unwrap_err();
        assert!(matches!(err, AppError::FfmpegNotFound));
    }
    assert!(!beside(&tool, "args").exists());
    let _ = try_to(Container::Mp4, usual(Some(720)));
    assert!(args_of(&tool).contains(&"b[height<=720]".into()));

    let (_tmp, tool) = setup(
        "yt-dlp",
        "echo 'ERROR: [x] v: Requested format is not available. Use' >&2; exit 1",
    );
    let tools = Tools {
        ytdlp: Some(tool),
        ffmpeg: None,
    };
    let options = save_options(Container::Mp4, usual(None));
    let err = save(&tools, &options, &cancel, &|_| ()).unwrap_err();
    assert!(matches!(err, AppError::FfmpegNotFound));
}

/// What yt-dlp prints for a video and an audio stream.
const TWO_STREAMS: &str = r#"cat <<'END'
[info] v: Downloading 1 format(s): 0+3
[streamstitch:title] {"title": "50% \"caf\u00e9\" \ud83d\nETA", "height": 720, "language": "spa"}
[download] Destination: DIR/v.f0.mp4
[streamstitch:stream] {"progress":{"status": "downloading", "downloaded_bytes": 1000, "total_bytes_estimate": 900.5, "eta": null},"info":{"vcodec": "avc1", "acodec": "none"}}
[streamstitch:stream] {"progress":{"status": "downloading", "downloaded_bytes": 2000, "total_bytes_estimate": 4000.5, "eta": 7},"info":{"vcodec": "avc1", "acodec": "none"}}
[streamstitch:stream] {"progress":{"status": "finished", "downloaded_bytes": 3000, "total_bytes": 3000},"info":{"vcodec": "avc1", "acodec": "none"}}
[download] DIR/v.f3.m4a has already been downloaded
[streamstitch:stream] {"progress":{"status": "finished", "total_bytes": 500},"info":{"vcodec": "none", "acodec": "mp4a"}}
[streamstitch:step] {"postprocessor": "Merger", "status": "started"}
[Merger] Merging formats into "DIR/v.mp4"
[streamstitch:step] {"postprocessor": "Merger", "status": "finished"}
[streamstitch:step] {"postprocessor": "MoveFiles", "status": "started"}
[streamstitch:file] "DIR/v \u00e9.mp4"
[streamstitch:stream] not JSON
END
printf 12345 > "DIR/v é.mp4""#;

#[test]
fn save_reports_the_title_the_streams_and_the_file() {
    let (tmp, saved, events) = save_with(TWO_STREAMS);
    let stream = |kind, received, total, eta, done| JobEvent::Stream {
        kind,
        received,
        total,
        eta,
        done,
    };
    use StreamKind::{Audio, Video};
    assert_eq!(
        events.without_logs(),
        [
            JobEvent::Title {
                title: "50% \"café\" \u{fffd}\nETA".into(),
                height: Some(720),
                language: Some("spa".into()),
            },
            // The estimate was smaller than what had come.
            stream(Video, 1000, None, None, false),
            stream(Video, 2000, Some(4000), Some(7), false),
            stream(Video, 3000, Some(3000), None, true),
            // Only its end is known.
            stream(Audio, 500, Some(500), None, true),
            JobEvent::Joining,
        ]
    );
    assert_eq!(
        saved.unwrap(),
        Saved {
            path: tmp.path().join("out/v é.mp4"),
            size: 5,
            files: 1,
            // One of its streams was there, not the file.
            already_there: false,
            repaired: false,
        }
    );
}

#[test]
fn the_lines_for_the_app_are_not_logged() {
    let (tmp, _, events) = save_with(TWO_STREAMS);
    let dir = tmp.path().display();
    assert_eq!(
        events.logs(),
        [
            "Downloading from: https://example.com/v",
            "[info] v: Downloading 1 format(s): 0+3",
            &format!("[download] Destination: {dir}/v.f0.mp4"),
            &format!("[download] {dir}/v.f3.m4a has already been downloaded"),
            &format!("[Merger] Merging formats into \"{dir}/v.mp4\""),
        ]
    );
}

#[test]
fn one_file_with_both_and_a_conversion() {
    let (_tmp, _, events) = save_with(
        r#"cat <<'END'
[streamstitch:title] {"title": "v"}
[streamstitch:stream] {"progress":{"status": "finished", "total_bytes": 9},"info":{}}
[streamstitch:step] {"postprocessor": "FixupM4a", "status": "started"}
[streamstitch:step] {"postprocessor": "ExtractAudio", "status": "started"}
END"#,
    );
    assert_eq!(
        events.without_logs(),
        [
            JobEvent::Title {
                title: "v".into(),
                height: None,
                language: None
            },
            JobEvent::Stream {
                kind: StreamKind::Both,
                received: 9,
                total: Some(9),
                eta: None,
                done: true,
            },
            JobEvent::Joining,
        ]
    );
}

#[test]
fn a_file_that_is_already_there_is_not_new() {
    // yt-dlp first says the name before the conversion to MP3.
    let (tmp, tool) = setup(
        "yt-dlp",
        r#"echo '[streamstitch:title] {"title": "v", "filename": "/x/v.m4a"}'; sleep 60"#,
    );
    let mut options = save_options(Container::Mp3, usual(None));
    options.folder = tmp.path().join("out");
    fs::create_dir(&options.folder).unwrap();
    fs::write(options.folder.join("v.mp3"), "12345").unwrap();
    let events = Jobs::default();
    let cancel = CancelToken::default();
    let start = Instant::now();
    let saved = save(&ytdlp(tool), &options, &cancel, &|e| events.push(e)).unwrap();
    assert!(start.elapsed() < Duration::from_secs(10));
    assert!(saved.already_there);
    assert_eq!((saved.path, saved.size), (options.folder.join("v.mp3"), 5));
    // The title only.
    assert_eq!(events.without_logs().len(), 1);
}

#[test]
fn a_playlist_counts_its_files() {
    let playlist = r#"cat <<'END'
[download] DIR/a.mp4 has already been downloaded
[streamstitch:file] "DIR/a.mp4"
[streamstitch:file] "DIR/b.mp4"
[streamstitch:file] "DIR/b.mp4"
END
printf 123 > DIR/a.mp4; printf 12 > DIR/b.mp4"#;
    let (tmp, saved, _) = save_with(playlist);
    assert_eq!(
        saved.unwrap(),
        Saved {
            path: tmp.path().join("out/b.mp4"),
            size: 5,
            files: 2,
            already_there: false,
            repaired: false,
        }
    );
}

#[test]
fn a_failed_save_gives_the_last_error() {
    let error = |body: &str| {
        let (_tmp, result, events) = save_with(body);
        (result.unwrap_err().to_string(), events.logs())
    };
    let (text, logs) =
        error("echo 'ERROR: one' >&2; echo 'ERROR: [x] two' >&2; echo 3 >&2; exit 1");
    assert_eq!(text, "[x] two");
    assert_eq!(logs[1..], ["ERROR: one", "ERROR: [x] two", "3"]);
    assert_eq!(
        error("exit 7").0,
        "Process failed with exit code 7: yt-dlp exited with an error"
    );
    assert_eq!(error("exit 0").0, "yt-dlp did not save any file.");
}

#[test]
fn only_whole_words_ask_to_sign_in() {
    let (_tmp, result, _) = save_with("echo 'ERROR: no video in blog index' >&2; exit 1");
    assert_eq!(result.unwrap_err().to_string(), "no video in blog index");
}

#[test]
fn a_playlist_that_fails_says_what_was_saved() {
    let (_tmp, result, _) = save_with(
        "touch DIR/a.mp4; echo '[streamstitch:file] \"DIR/a.mp4\"'; echo 'ERROR: gone' >&2; exit 1",
    );
    assert_eq!(
        result.unwrap_err().to_string(),
        "gone (1 other video was saved)"
    );
}

#[test]
fn a_video_that_needs_an_account_says_so() {
    let needs_sign_in = |line: &str, code: u32| {
        let (_tmp, result, _) = save_with(&format!("cat >&2 <<'END'\n{line}\nEND\nexit {code}"));
        matches!(result, Err(AppError::SignInNeeded))
    };
    for line in [
        "ERROR: [youtube] x: Sign in to confirm you’re not a bot.",
        "ERROR: [x] Requested content is not available, rate-limit reached or login required",
        "ERROR: Only for registered users. Use --cookies-from-browser or --cookies",
        "ERROR: Join this channel to get access to members-only content",
        "ERROR: [youtube] x: Private video",
        "ERROR: Private video\nERROR: another",
    ] {
        assert!(needs_sign_in(line, 1), "{line}");
    }
    for line in [
        "ERROR: [x] Video unavailable",
        "ERROR: could not find firefox cookies database in '/x'",
        "WARNING: Private video",
    ] {
        assert!(!needs_sign_in(line, 1), "{line}");
    }
    assert!(!needs_sign_in("ERROR: Private video", 0));
    assert_eq!(
        AppError::SignInNeeded.to_string(),
        "This video needs you to be signed in"
    );
}

// ---- look_up ----

fn look_up_in(json: &str) -> (Result<LinkInfo, AppError>, Jobs) {
    let tmp = tempfile::tempdir().unwrap();
    let body = format!("echo note >&2\ncat <<'END'\n{json}\nEND");
    let tool = script(tmp.path(), "yt-dlp", &body);
    let events = Jobs::default();
    let cancel = CancelToken::default();
    let info = look_up(&ytdlp(tool), URL, None, &cancel, &|e| events.push(e));
    (info, events)
}

fn video(id: &str, height: Option<u32>, size: Option<u64>, has_audio: bool) -> VideoChoice {
    VideoChoice {
        id: id.into(),
        height,
        size,
        has_audio,
        extension: None,
    }
}

fn audio(id: &str, language: Option<&str>, size: Option<u64>) -> AudioChoice {
    AudioChoice {
        id: id.into(),
        language: language.map(Into::into),
        size,
    }
}

#[test]
fn look_up_arguments() {
    let tmp = tempfile::tempdir().unwrap();
    let tool = script(tmp.path(), "yt-dlp", RECORD_ARGS);
    let cancel = CancelToken::default();
    look_up(&ytdlp(tool.clone()), "-U", Some("edge"), &cancel, &|_| ()).unwrap_err();
    assert_eq!(
        args_of(&tool),
        [
            "-J",
            "--flat-playlist",
            "--no-playlist",
            "--cookies-from-browser",
            "edge",
            "--no-warnings",
            "--encoding",
            "utf-8",
            "--",
            "-U"
        ]
    );
}

#[test]
fn look_up_gives_the_best_of_each_height_and_language() {
    // From worst to best, as yt-dlp sorts them. The title ends in half an emoji.
    let (info, events) = look_up_in(
        r#"{"title": "caf\u00e9 \ud83d", "duration": 10.5, "formats": [
{"format_id": "sb0", "vcodec": "none", "acodec": "none", "height": 90, "ext": "mhtml"},
{"format_id": "a-low", "vcodec": "none", "acodec": "opus", "language": "en", "filesize": 1},
{"format_id": "a-en", "vcodec": "none", "acodec": "mp4a", "language": "en", "filesize": 100, "filesize_approx": 7},
{"format_id": "a-fr", "vcodec": "none", "acodec": "mp4a", "language": "fr", "filesize": null, "filesize_approx": 90.6},
{"format_id": "a-x", "vcodec": "none", "acodec": "mp4a", "tbr": 8},
{"format_id": "v1080", "vcodec": "avc1", "acodec": "none", "height": 1080},
{"format_id": "v360", "vcodec": "avc1", "acodec": "none", "height": 360, "filesize": 5},
{"format_id": "v720-low", "vcodec": "avc1", "acodec": "none", "height": 720, "filesize": 6},
{"format_id": "v720", "vcodec": "av01", "acodec": "none", "height": 720, "filesize": 7},
{"format_id": "both360", "vcodec": "avc1", "acodec": "mp4a", "height": 360, "filesize": 8},
{"format_id": "both240", "vcodec": "avc1", "acodec": "mp4a", "height": 240, "filesize": 9}]}"#
            .replace('\n', "")
            .as_str(),
    );
    let info = info.unwrap();
    assert_eq!(info.title, "café \u{fffd}");
    assert_eq!(info.duration, Some(10.5));
    assert_eq!(
        info.videos,
        [
            video("v1080", Some(1080), None, false),
            video("v720", Some(720), Some(7), false),
            video("v360", Some(360), Some(5), false),
            video("both240", Some(240), Some(9), true),
        ]
    );
    assert_eq!(
        info.audios,
        [
            // 8 kbit/s for 10.5 s.
            audio("a-x", None, Some(10_500)),
            audio("a-fr", Some("fr"), Some(90)),
            audio("a-en", Some("en"), Some(100)),
        ]
    );
    // The JSON is not logged.
    assert_eq!(
        events.all(),
        [
            JobEvent::Log(format!("Looking up: {URL}")),
            JobEvent::Log("note".into())
        ]
    );
}

#[test]
fn a_site_with_combined_formats_only() {
    // A plain link to a file: its codecs are not known.
    let (info, _) = look_up_in(
        r#"{"title": "v", "formats": [{"format_id": "0", "tbr": 8}, {"format_id": "hd", "height": 720, "vcodec": "avc1", "acodec": "mp4a"}]}"#,
    );
    let info = info.unwrap();
    assert_eq!(info.duration, None);
    assert_eq!(
        info.videos,
        [
            video("hd", Some(720), None, true),
            video("0", None, None, true)
        ]
    );
    assert_eq!(info.audios, []);
}

#[test]
fn a_video_without_sound_is_not_preferred_when_no_sound_can_be_added() {
    let (info, _) = look_up_in(
        r#"{"title": "v", "formats": [{"format_id": "both", "height": 720, "vcodec": "avc1", "acodec": "mp4a"}, {"format_id": "mute", "height": 720, "vcodec": "avc1", "acodec": "none"}]}"#,
    );
    assert_eq!(info.unwrap().videos, [video("both", Some(720), None, true)]);
}

#[test]
fn a_playlist_cannot_be_looked_up() {
    let (info, _) = look_up_in(r#"{"_type": "playlist", "title": "p", "entries": [{}, {}]}"#);
    assert_eq!(
        info.unwrap_err().to_string(),
        "This link is a playlist. Choose works with one video, Save gets them all."
    );
}

#[test]
fn a_failed_look_up_gives_the_reason() {
    let error = |body: &str| {
        let tmp = tempfile::tempdir().unwrap();
        let tool = script(tmp.path(), "yt-dlp", body);
        look_up(&ytdlp(tool), URL, None, &CancelToken::default(), &|_| ()).unwrap_err()
    };
    assert_eq!(
        error("echo null; echo 'ERROR: [x] gone' >&2; exit 1").to_string(),
        "[x] gone"
    );
    assert!(matches!(
        error("echo 'ERROR: login required' >&2; exit 1"),
        AppError::SignInNeeded
    ));
    assert_eq!(
        error("echo '{broken'").to_string(),
        "yt-dlp gave no details about this link."
    );
    assert_eq!(
        error(r#"echo '{"title": "v", "formats": []}'"#).to_string(),
        "There is nothing to save at this link."
    );
}

// ---- join ----

fn join_inputs(dir: &Path, video: &[u8], audio: &[u8]) -> (PathBuf, PathBuf, PathBuf) {
    let files = (
        dir.join("v.m4s"),
        dir.join("a.m4s"),
        dir.join("new/out.mp4"),
    );
    fs::write(&files.0, video).unwrap();
    fs::write(&files.1, audio).unwrap();
    files
}

#[test]
fn join_repairs_padded_headers() {
    for (video, audio, repaired) in [
        (padded(), GOOD.to_vec(), true),
        (GOOD.to_vec(), padded(), true),
        (GOOD.to_vec(), GOOD.to_vec(), false),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let tool = script(tmp.path(), "ffmpeg", FAKE_FFMPEG);
        let (v, a, out) = join_inputs(tmp.path(), &video, &audio);
        assert_eq!(needs_repair(&v) || needs_repair(&a), repaired);

        let events = Jobs::default();
        let cancel = CancelToken::default();
        let saved = join(&ffmpeg(tool.clone()), &v, &a, &out, &cancel, &|e| {
            events.push(e)
        });
        assert_eq!(
            saved.unwrap(),
            Saved {
                path: out,
                size: 1 << 20,
                files: 1,
                already_there: false,
                repaired,
            }
        );
        assert_eq!(fs::read(beside(&tool, "video")).unwrap(), GOOD);
        assert_eq!(fs::read(beside(&tool, "audio")).unwrap(), GOOD);
        assert_eq!(fs::read(&v).unwrap(), video);
        assert_eq!(events.without_logs(), [JobEvent::Joining]);
    }
    assert!(!needs_repair(Path::new("/nowhere/v.m4s")));
}

#[test]
fn a_failed_join_gives_the_reason() {
    let tmp = tempfile::tempdir().unwrap();
    let tool = ffmpeg(script(tmp.path(), "ffmpeg", FAKE_FFMPEG));
    let (v, a, out) = join_inputs(tmp.path(), b"BAD", GOOD);
    let cancel = CancelToken::default();
    let error = |v: &Path, out: &Path| {
        join(&tool, v, &a, out, &cancel, &|_| ())
            .unwrap_err()
            .to_string()
    };
    assert_eq!(error(&v, &out), "FFmpeg could not join them: bad input");
    let gone = tmp.path().join("gone.m4s");
    assert_eq!(
        error(&gone, &out),
        format!("File not found: {}", gone.display())
    );
}

#[test]
fn join_never_writes_over_its_own_files() {
    let tmp = tempfile::tempdir().unwrap();
    let tool = script(tmp.path(), "ffmpeg", FAKE_FFMPEG);
    // Repaired, so ffmpeg would read a copy and not see that they are the same.
    let (v, a, _) = join_inputs(tmp.path(), &padded(), &padded());
    let cancel = CancelToken::default();
    for out in [&v, &a] {
        let err = join(&ffmpeg(tool.clone()), &v, &a, out, &cancel, &|_| ()).unwrap_err();
        assert_eq!(
            err.to_string(),
            "The new file cannot replace one of the two it is made from."
        );
        assert_eq!(fs::read(out).unwrap(), padded());
    }
}

#[test]
fn a_join_that_does_not_finish_keeps_the_file_that_was_there() {
    for ending in ["echo started; sleep 60", "echo full >&2; exit 1"] {
        let tmp = tempfile::tempdir().unwrap();
        let body = format!("for out; do :; done; echo half > \"$out\"; {ending}");
        let tool = script(tmp.path(), "ffmpeg", &body);
        let (v, a, out) = join_inputs(tmp.path(), GOOD, GOOD);
        fs::create_dir(out.parent().unwrap()).unwrap();
        fs::write(&out, "from before").unwrap();

        let cancel = CancelToken::default();
        join(&ffmpeg(tool), &v, &a, &out, &cancel, &|event| {
            if event == JobEvent::Log("started".into()) {
                cancel.cancel();
            }
        })
        .unwrap_err();
        assert_eq!(fs::read_to_string(&out).unwrap(), "from before");
        assert_eq!(fs::read_dir(out.parent().unwrap()).unwrap().count(), 1);
    }
}

#[test]
fn a_failed_join_gives_the_line_that_says_why() {
    let tmp = tempfile::tempdir().unwrap();
    let body = r#"cat >&2 <<'END'
ffmpeg version 9.1
Input #0, mov, from 'Terror film.mp4':
    title           : Could not sleep
Stream mapping:
[mp4 @ 0x7f8] Could not find tag for codec vorbis in stream #1, codec not currently supported in container
[out#0/mp4 @ 0x7f9] Could not write header (incorrect codec parameters ?): Invalid argument
Conversion failed!
END
exit 1"#;
    let tool = ffmpeg(script(tmp.path(), "ffmpeg", body));
    let (v, a, out) = join_inputs(tmp.path(), GOOD, GOOD);
    let err = join(&tool, &v, &a, &out, &CancelToken::default(), &|_| ()).unwrap_err();
    assert_eq!(
        err.to_string(),
        "FFmpeg could not join them: Could not find tag for codec vorbis in stream #1, \
         codec not currently supported in container"
    );
}

// ---- join_folder ----

/// The names of the files made from pairs with these titles.
fn names_for(titles: &[&str]) -> Vec<String> {
    let tmp = tempfile::tempdir().unwrap();
    let tool = script(tmp.path(), "ffmpeg", FAKE_FFMPEG);
    let pair = |(i, title): (usize, &&str)| cache_pair(tmp.path(), &i.to_string(), title, GOOD);
    let pairs: Vec<_> = titles.iter().enumerate().map(pair).collect();
    let events = Jobs::default();
    let out = tmp.path().join("new/out");
    let cancel = CancelToken::default();
    join_folder(&ffmpeg(tool), &pairs, &out, &cancel, &|e| events.push(e)).unwrap();
    let name = |event| match event {
        JobEvent::PairFinished { result, .. } => {
            let path = result.unwrap().path;
            assert_eq!(path.parent(), Some(out.as_path()));
            Some(path.file_name()?.to_str()?.to_string())
        }
        _ => None,
    };
    events.all().into_iter().filter_map(name).collect()
}

#[test]
fn a_folder_goes_on_after_a_failure() {
    let tmp = tempfile::tempdir().unwrap();
    let tool = script(tmp.path(), "ffmpeg", FAKE_FFMPEG);
    let pairs = [
        cache_pair(tmp.path(), "1", "One", b"BAD"),
        cache_pair(tmp.path(), "2", "Two", &padded()),
    ];
    let events = Jobs::default();
    let cancel = CancelToken::default();
    let emit = |e| events.push(e);
    let result = join_folder(&ffmpeg(tool), &pairs, tmp.path(), &cancel, &emit).unwrap();

    assert_eq!(result, FolderResult { ok: 1, failed: 1 });
    assert_eq!(
        events.without_logs(),
        [
            JobEvent::PairStarted { index: 0 },
            JobEvent::PairFinished {
                index: 0,
                result: Err("FFmpeg could not join them: bad input".into()),
            },
            JobEvent::PairStarted { index: 1 },
            JobEvent::PairFinished {
                index: 1,
                result: Ok(Saved {
                    path: tmp.path().join("Two.mp4"),
                    size: 1 << 20,
                    files: 1,
                    already_there: false,
                    repaired: true,
                }),
            },
        ]
    );
}

#[test]
fn equal_names_are_numbered() {
    assert_eq!(
        names_for(&["A/b", "a:B", "É", "é", "A_b (2)", "a?b"]),
        [
            "A_b.mp4",
            "a_B (2).mp4",
            "É.mp4",
            "é (2).mp4",
            "A_b _2_.mp4",
            "a_b (3).mp4"
        ]
    );
}

#[test]
fn a_joined_folder_replaces_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let tool = script(tmp.path(), "ffmpeg", FAKE_FFMPEG);
    let pairs = [cache_pair(tmp.path(), "1", "One", GOOD)];
    fs::write(tmp.path().join("One.mp4"), "from before").unwrap();
    let cancel = CancelToken::default();
    join_folder(&ffmpeg(tool), &pairs, tmp.path(), &cancel, &|_| ()).unwrap();
    let before = fs::read_to_string(tmp.path().join("One.mp4")).unwrap();
    assert_eq!(before, "from before");
    assert!(tmp.path().join("One (2).mp4").exists());
}

#[test]
fn a_title_without_a_usable_name_gets_one() {
    assert_eq!(
        names_for(&["", " ", ".."]),
        ["Untitled.mp4", "Untitled (2).mp4", "Untitled (3).mp4"]
    );
}

// ---- all ----

#[test]
fn a_job_without_its_tool_starts_nothing() {
    let none = Tools::default();
    let cancel = CancelToken::default();
    let events = Jobs::default();
    let emit = |e| events.push(e);
    let out = Path::new("/nowhere/out");

    let options = save_options(Container::Mp4, usual(None));
    let err = save(&none, &options, &cancel, &emit).unwrap_err();
    assert!(matches!(err, AppError::YtDlpNotFound));
    let err = look_up(&none, URL, None, &cancel, &emit).unwrap_err();
    assert!(matches!(err, AppError::YtDlpNotFound));
    let err = join(&none, out, out, out, &cancel, &emit).unwrap_err();
    assert!(matches!(err, AppError::FfmpegNotFound));
    let err = join_folder(&none, &[], out, &cancel, &emit).unwrap_err();
    assert!(matches!(err, AppError::FfmpegNotFound));
    assert_eq!(events.all(), []);

    // Removed after the app found it.
    let gone = ytdlp("/nowhere/yt-dlp".into());
    let err = save(&gone, &options, &cancel, &emit).unwrap_err();
    assert_eq!(
        err.to_string(),
        "'/nowhere/yt-dlp' not found. Make sure it is installed."
    );
}

#[test]
fn a_cancelled_token_starts_nothing() {
    let (_tmp, tool) = setup("yt-dlp", RECORD_ARGS);
    let cancel = CancelToken::default();
    cancel.clone().cancel();
    let options = save_options(Container::Mp4, usual(None));
    let result = save(&ytdlp(tool.clone()), &options, &cancel, &|_| ());
    assert!(matches!(result, Err(AppError::Cancelled)));
    assert!(!beside(&tool, "args").exists());
}

#[test]
fn a_process_that_keeps_the_output_open_is_not_waited_for() {
    let options = save_options(Container::Mp4, usual(None));

    let (_tmp, tool) = setup("yt-dlp", ESCAPED_CHILD);
    let cancel = CancelToken::default();
    let cancelled_at = Mutex::new(None);
    let result = save(&ytdlp(tool.clone()), &options, &cancel, &|event| {
        if event == JobEvent::Log("started".into()) {
            *cancelled_at.lock().unwrap() = Some(Instant::now());
            cancel.cancel();
        }
    });
    assert!(matches!(result, Err(AppError::Cancelled)));
    let cancelled_at = cancelled_at.lock().unwrap().expect("never started");
    assert!(cancelled_at.elapsed() < Duration::from_secs(2));
    let pid = child_pid(&tool);
    assert!(is_alive(pid), "the test needs a child that survives");
    unsafe { libc::kill(pid, libc::SIGKILL) };

    // The same at a normal end.
    let (_tmp, tool) = setup("yt-dlp", r#"sleep 60 & echo $! > "$0.pid"; echo bye"#);
    let events = Jobs::default();
    let start = Instant::now();
    let _ = save(
        &ytdlp(tool.clone()),
        &options,
        &CancelToken::default(),
        &|e| events.push(e),
    );
    assert!(start.elapsed() < Duration::from_secs(10));
    assert_eq!(events.logs()[1..], ["bye"]);
    unsafe { libc::kill(child_pid(&tool), libc::SIGKILL) };
}

/// Runs a job that starts `SLEEPING_CHILD`, and cancels it when it prints.
fn cancel_job(
    name: &str,
    run: impl FnOnce(&Path, &Path, &CancelToken, EmitJob) -> Result<(), AppError>,
) -> Vec<JobEvent> {
    // On stderr, since `look_up` does not log the other.
    let body = SLEEPING_CHILD.replace("echo started", "echo started >&2");
    let (tmp, tool) = setup(name, &body);
    let cancel = CancelToken::default();
    let events = Jobs::default();
    let result = run(tmp.path(), &tool, &cancel, &|event| {
        if event == JobEvent::Log("started".into()) {
            cancel.cancel();
        }
        events.push(event);
    });
    assert!(matches!(result, Err(AppError::Cancelled)));
    assert_dies(child_pid(&tool));
    events.all()
}

#[test]
fn cancel_stops_every_job_and_its_children() {
    cancel_job("yt-dlp", |_, tool, cancel, emit| {
        let options = save_options(Container::Mp4, usual(None));
        save(&ytdlp(tool.into()), &options, cancel, emit).map(drop)
    });
    cancel_job("yt-dlp", |_, tool, cancel, emit| {
        look_up(&ytdlp(tool.into()), URL, None, cancel, emit).map(drop)
    });
    cancel_job("ffmpeg", |dir, tool, cancel, emit| {
        let (v, a, out) = join_inputs(dir, GOOD, GOOD);
        join(&ffmpeg(tool.into()), &v, &a, &out, cancel, emit).map(drop)
    });
    // Even on the last pair, which has no result then.
    let events = cancel_job("ffmpeg", |dir, tool, cancel, emit| {
        let pairs = [cache_pair(dir, "1", "One", GOOD)];
        join_folder(&ffmpeg(tool.into()), &pairs, dir, cancel, emit).map(drop)
    });
    assert!(!events
        .iter()
        .any(|event| matches!(event, JobEvent::PairFinished { .. })));
}
