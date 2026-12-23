//! Stands in for GitHub's release pages, on a local port.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use sha2::{Digest, Sha256};

pub const ASSET: &str = if cfg!(target_os = "macos") {
    "yt-dlp_macos"
} else {
    "yt-dlp_linux"
};

pub struct Release {
    pub tag: String,
    pub file: Vec<u8>,
    pub sums: String,
    /// The path that answers with an HTTP error.
    pub broken: Option<&'static str>,
    /// Stop halfway through the file and keep the connection open.
    pub stall: bool,
}

impl Release {
    /// A script that says it is `version` and saves its other arguments, one
    /// per line, in `<script>.args`.
    pub fn new(version: &str) -> Self {
        Self::with_file(version, &fake_ytdlp(version))
    }

    pub fn with_file(tag: &str, body: &str) -> Self {
        let file = format!("#!/bin/sh\n{body}\n").into_bytes();
        let sum: String = Sha256::digest(&file)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let other = "0".repeat(64);
        Self {
            tag: tag.into(),
            file,
            sums: format!("{other}  yt-dlp\n{sum}  {ASSET}\n{other}  {ASSET}.zip\n"),
            broken: None,
            stall: false,
        }
    }
}

pub fn fake_ytdlp(version: &str) -> String {
    format!(
        r#"if [ "$1" = --version ]; then echo {version}; exit; fi
printf '%s\n' "$@" > "$0.args""#
    )
}

pub struct Server {
    pub url: String,
    requests: Arc<Mutex<Vec<String>>>,
}

impl Server {
    pub fn start(release: Release) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::<Mutex<Vec<String>>>::default();
        let seen = Arc::clone(&requests);
        std::thread::spawn(move || {
            let mut stalled = Vec::new();
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let path = read_path(&stream);
                seen.lock().unwrap().push(path.clone());
                // Fails when the client has gone, as after a cancel.
                let _ = answer(&mut stream, &release, &path);
                if release.stall && path == "/files/1" {
                    stalled.push(stream);
                }
            }
        });
        Self { url, requests }
    }

    pub fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

fn read_path(stream: &TcpStream) -> String {
    let mut lines = BufReader::new(stream).lines().map_while(Result::ok);
    let first = lines.next().unwrap_or_default();
    lines.find(|line| line.is_empty());
    first.split(' ').nth(1).unwrap_or_default().into()
}

fn answer(stream: &mut TcpStream, release: &Release, path: &str) -> std::io::Result<()> {
    let tag = &release.tag;
    let mut send = |status: &str, header: &str, body: &[u8], length: usize| {
        write!(
            stream,
            "HTTP/1.1 {status}\r\n{header}Content-Length: {length}\r\nConnection: close\r\n\r\n"
        )?;
        stream.write_all(body)
    };
    if release.broken == Some(path) {
        send("500 Internal Server Error", "", b"", 0)
    } else if path == "/latest" {
        let location = format!("Location: https://example.com/releases/tag/{tag}\r\n");
        send("302 Found", &location, b"", 0)
    } else if path == format!("/download/{tag}/SHA2-256SUMS") {
        send("200 OK", "", release.sums.as_bytes(), release.sums.len())
    } else if path == format!("/download/{tag}/{ASSET}") {
        // GitHub keeps the files elsewhere.
        send("302 Found", "Location: /files/1\r\n", b"", 0)
    } else if path == "/files/1" {
        let length = release.file.len();
        let sent = if release.stall { length / 2 } else { length };
        send("200 OK", "", &release.file[..sent], length)
    } else {
        send("404 Not Found", "", b"", 0)
    }
}
