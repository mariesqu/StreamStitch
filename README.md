# StreamStitch

**Download and merge video + audio streams from 1000+ sites. Paste a URL, pick quality, done.**

StreamStitch is a desktop GUI app that handles the full workflow of downloading and merging separate video and audio streams into a single playable file. Built on top of [yt-dlp](https://github.com/yt-dlp/yt-dlp) and [FFmpeg](https://ffmpeg.org/), it provides a simple interface for what normally requires command-line knowledge.

Originally built to solve the common problem of merging bilibili's separated M4S video and audio files, StreamStitch grew into a general-purpose downloader that supports over 1000 websites.

---

## Features

- **One-click URL download** — paste a URL from bilibili, YouTube, Twitter, TikTok, Reddit, and 1000+ supported sites, select quality, and download a fully merged video
- **Quality selection** — choose Best, 1080p, 720p, 480p, or extract audio-only as MP3
- **Manual merge** — select separate video and audio files (M4S, MP4, M4A, MKV, WebM, etc.) and merge them locally
- **Bilibili M4S header repair** — automatically detects and strips the garbage padding bytes that bilibili prepends to VIP M4S downloads
- **Batch processing** — point to a bilibili cache folder and merge all video+audio pairs at once, with automatic title detection from metadata
- **Browser cookie support** — use cookies from Chrome, Firefox, Edge, Brave, or Opera for premium/VIP content that requires login
- **No re-encoding** — uses stream copying by default for instant merging with zero quality loss
- **Real-time progress** — live download progress and merge status in the built-in log

---

## Screenshots

> *Coming soon — contributions welcome!*

---

## Requirements

- **Python 3.8+**
- **FFmpeg** — download from [ffmpeg.org](https://ffmpeg.org/download.html) and add to your system PATH
- **yt-dlp** — required for URL downloads (the app can install it for you, or install manually)

---

## Installation

### 1. Clone the repo

```bash
git clone https://github.com/mariesqu/StreamStitch-.git
cd StreamStitch
```

### 2. Install yt-dlp

```bash
pip install yt-dlp
```

### 3. Install FFmpeg

**Windows:** Download from [ffmpeg.org](https://ffmpeg.org/download.html), extract, and add the `bin` folder to your system PATH.

**macOS:**
```bash
brew install ffmpeg
```

**Linux:**
```bash
sudo apt install ffmpeg
```

### 4. Run StreamStitch

```bash
python streamstitch.py
```

---

## Usage

### URL Download (paste & go)

1. Copy a video URL from any supported site
2. Open StreamStitch and click **Paste** (or paste manually)
3. Select your preferred quality and format
4. Click **Download & Merge**
5. The merged video is saved to your Downloads folder

### Manual Merge

1. Switch to the **Manual Merge** tab
2. Browse for your video file (.m4s, .mp4, .mkv, etc.)
3. Browse for your audio file (.m4s, .m4a, .mp3, etc.)
4. Choose an output filename
5. Click **Merge Files**

The app automatically detects and fixes bilibili M4S files that have corrupted headers.

### Batch Mode (bilibili cache)

1. Switch to the **Batch (Cache Folder)** tab
2. Browse to your bilibili app's download/cache folder
3. Click **Scan** to find all video+audio pairs
4. Select an output folder
5. Click **Batch Merge** to process all files at once

Bilibili stores cached videos at:
- **Windows:** `%LOCALAPPDATA%\com.bilibili.app\download`
- **Android:** `/Android/data/tv.danmaku.bili/download`

---

## Supported Sites

StreamStitch supports any site that yt-dlp supports, including:

bilibili.com, bilibili.tv, YouTube, Twitter/X, TikTok, Reddit, Instagram, Twitch, Vimeo, Dailymotion, SoundCloud, Youku, Niconico, and [1000+ more](https://github.com/yt-dlp/yt-dlp/blob/master/supportedsites.md).

---

## How It Works

Many video platforms serve video and audio as separate streams (MPEG-DASH or HLS). This is especially common with bilibili, which uses the `.m4s` format.

StreamStitch handles this by:

1. **Downloading** both streams via yt-dlp
2. **Fixing headers** if needed (bilibili VIP downloads sometimes have padding bytes before the actual MP4 atoms)
3. **Merging** video + audio into a single file using FFmpeg's stream copy (no re-encoding, no quality loss)

---

## Troubleshooting

**"yt-dlp not found"**
Install it with `pip install yt-dlp` or click the built-in Install button in the app.

**"FFmpeg not found"**
Download FFmpeg from [ffmpeg.org](https://ffmpeg.org/download.html) and make sure it's in your system PATH. Verify by running `ffmpeg -version` in a terminal.

**Bilibili 1080p downloads fail or show low quality**
Enable the "Use browser cookies" option and select your browser. You need to be logged into bilibili in that browser. 1080p+ content requires a bilibili account (VIP for highest quality).

**M4S files won't merge**
Make sure "Auto-fix M4S headers" is checked. Some bilibili downloads have padding bytes that need to be stripped before FFmpeg can process them.

**Download is slow or fails**
Try updating yt-dlp to the latest version: `pip install -U yt-dlp`. Sites frequently change their APIs and yt-dlp releases updates to keep up.

---

## Contributing

Contributions are welcome! Feel free to:

- Report bugs or request features via [Issues](https://github.com/mariesqu/StreamStitch-/issues)
- Submit pull requests for improvements
- Add translations or documentation
- Share screenshots for the README

---

## Disclaimer

StreamStitch is provided for **personal and educational use only**. Users are responsible for complying with the terms of service of any website they download from, as well as applicable copyright laws in their jurisdiction. The developer is not responsible for any misuse of this tool.

This project is not affiliated with bilibili, YouTube, or any other platform.

---

## License

This project is licensed under the [MIT License](LICENSE).

---

## Acknowledgments

- [yt-dlp](https://github.com/yt-dlp/yt-dlp) — the backbone for downloading from 1000+ sites
- [FFmpeg](https://ffmpeg.org/) — the engine behind all video/audio processing
- Built with Python and Tkinter
