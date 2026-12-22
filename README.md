# StreamStitch

**The easiest way to download and save videos from 1000+ websites — no command line needed.**

StreamStitch is a free, open-source desktop app for Windows, macOS, and Linux. Paste a URL, pick your quality, and get a single, fully playable video file. It also handles merging separate video and audio files (especially useful for bilibili downloads).

> **[⬇ Download the latest version](https://github.com/mariesqu/StreamStitch-/releases/latest)**

---

## What can it do?

| Feature | Description |
|---|---|
| **Download from 1000+ sites** | YouTube, bilibili, Twitter/X, TikTok, Reddit, Instagram, Twitch, and more |
| **Pick your quality** | Best available, 1080p, 720p, 480p, or audio-only MP3 |
| **Merge video + audio** | Combine separate video and audio files into one — no quality loss |
| **Fix bilibili files** | Automatically repairs the broken headers in bilibili VIP downloads |
| **Batch processing** | Merge an entire bilibili download folder in one click |
| **Browser cookies** | Log into Chrome, Firefox, Edge, Brave, or Opera to access VIP/premium content |
| **No re-encoding** | Merging is instant — it copies streams directly without touching quality |

---

## Screenshots

> *Coming soon — contributions welcome!*

---

## Installation

StreamStitch ships as a single installer — no Python, no command line, no extra software required. Everything is bundled inside.

### Windows

1. Go to the **[Releases page](https://github.com/mariesqu/StreamStitch-/releases/latest)**
2. Download **`StreamStitch_1.0.0_x64-setup.exe`** (or the `.msi` file)
3. Run the installer — Windows may show a SmartScreen warning (click **"More info" → "Run anyway"**)
4. Launch StreamStitch from your Start Menu

> **Note on the SmartScreen warning:** This appears because the app isn't code-signed yet. It's safe — the source code is fully open and auditable right here. We're working on getting a signing certificate.

### macOS

1. Go to the **[Releases page](https://github.com/mariesqu/StreamStitch-/releases/latest)**
2. Download **`StreamStitch_1.0.0_x64.dmg`** (Intel) or **`StreamStitch_1.0.0_aarch64.dmg`** (Apple Silicon / M1/M2/M3)
3. Open the `.dmg` and drag StreamStitch to your Applications folder
4. On first launch, right-click the app → **Open** (macOS Gatekeeper will ask for confirmation the first time)

> StreamStitch needs macOS 12 (Monterey) or later.

> **Not sure which Mac you have?** Click the Apple menu → "About This Mac". If it says "Apple M1/M2/M3" download the `aarch64` version. Otherwise download `x64`.

### Linux

1. Go to the **[Releases page](https://github.com/mariesqu/StreamStitch-/releases/latest)**
2. Download the right package for your distribution:
   - **Ubuntu / Debian / Mint:** `StreamStitch_1.0.0_amd64.deb`
   - **Fedora / RHEL / openSUSE:** `StreamStitch-1.0.0-1.x86_64.rpm`
   - **Any distro (AppImage):** `StreamStitch_1.0.0_amd64.AppImage`
3. Install it:
   ```bash
   # Debian/Ubuntu
   sudo dpkg -i StreamStitch_1.0.0_amd64.deb

   # AppImage (no install needed — just run it)
   chmod +x StreamStitch_1.0.0_amd64.AppImage
   ./StreamStitch_1.0.0_amd64.AppImage
   ```

---

## How to use it

### Download a video from any website

1. Open StreamStitch — you'll be on the **URL Download** tab by default
2. Copy a video URL from any supported site (YouTube, bilibili, TikTok, etc.)
3. Click **Paste** in the app (or paste manually into the URL box)
4. Pick your preferred **Quality** and **Format**
5. Click **Browse** to choose where to save the file
6. Click **Download & Merge** — the video will be saved as a single file

**For VIP / premium content:** Check the "Use browser cookies" box and pick the browser you're logged in with.

---

### Merge local video + audio files

Use this when you already have separate video and audio files (common with bilibili `.m4s` downloads).

1. Switch to the **Manual Merge** tab
2. Browse for your **video file** (.m4s, .mp4, .mkv, .webm, etc.)
3. Browse for your **audio file** (.m4s, .m4a, .mp3, .aac, etc.)
4. Choose the **output file** name and location
5. Leave "Auto-fix M4S headers" checked if you're working with bilibili files
6. Click **Merge Files**

---

### Batch merge a bilibili download folder

Use this to merge all videos in a bilibili cache folder at once.

1. Switch to the **Batch Merge** tab
2. Click **Browse** to select your bilibili cache folder
3. Click **Scan** — the app will find all video+audio pairs and list them
4. Choose an **output folder** for the merged files
5. Click **Batch Merge** — all pairs are processed in order

**Where is my bilibili cache?**
- **Windows:** `C:\Users\YourName\AppData\Local\com.bilibili.app\download`
- **Android:** `/Android/data/tv.danmaku.bili/download` (transfer to PC first)

---

### Update yt-dlp

yt-dlp is the part that knows the websites, and it changes more often than StreamStitch. Click **Update yt-dlp** at the top of the window to get its latest version. The next download uses it, with no restart. The version in use is shown next to the button.

The update comes from [yt-dlp's releases on GitHub](https://github.com/yt-dlp/yt-dlp/releases) and is checked before it is used. If anything goes wrong, or you cancel, the version you had stays in use. FFmpeg is not updated.

The new yt-dlp is a copy of its own, and the installed app is not changed:
- **Windows:** `%LOCALAPPDATA%\StreamStitch\updates\yt-dlp.exe`
- **macOS:** `~/Library/Application Support/StreamStitch/updates/yt-dlp`
- **Linux:** `~/.local/share/StreamStitch/updates/yt-dlp`

StreamStitch uses this copy or the one it came with, whichever is newer. Uninstalling StreamStitch leaves the copy: delete that folder to remove it.

---

## Supported websites

StreamStitch works with any site that yt-dlp supports — that's over 1,000 websites, including:

**Video:** YouTube, bilibili, TikTok, Twitter/X, Reddit, Vimeo, Dailymotion, Twitch, Niconico, Youku, iQIYI, Netflix (with cookies), and hundreds more.

**Audio:** SoundCloud, Bandcamp, Mixcloud, and others.

Full list: [yt-dlp supported sites](https://github.com/yt-dlp/yt-dlp/blob/master/supportedsites.md)

---

## Troubleshooting

### "yt-dlp not found" or "FFmpeg not found"

Both tools are bundled inside the installer and should work automatically. If you see this error, try reinstalling StreamStitch. For yt-dlp, **Update yt-dlp** also installs it. Make sure you downloaded the correct version for your operating system.

### Bilibili 1080p shows low quality or fails

Enable the **"Use browser cookies"** option and select the browser where you're logged into bilibili. High-quality downloads (1080p+) require a bilibili account, and the highest quality (1080p60 / 4K) requires a VIP subscription.

### M4S files won't merge

Make sure **"Auto-fix M4S headers"** is checked in the Manual Merge tab. bilibili VIP downloads often have extra padding bytes at the start of the file that need to be stripped before merging.

### Windows SmartScreen blocks the installer

Click **"More info"** and then **"Run anyway"**. The warning appears because the app isn't code-signed with a commercial certificate yet. The source code is fully open — you can review it yourself.

### macOS says "app is damaged" or won't open

Open Terminal and run:
```bash
xattr -rd com.apple.quarantine /Applications/StreamStitch.app
```
This removes the quarantine flag macOS adds to unsigned apps downloaded from the internet.

### Download is slow or a site stopped working

Websites change, and yt-dlp (the download engine) releases frequent updates to keep up. Click **Update yt-dlp** at the top of the window, then try again. See [Update yt-dlp](#update-yt-dlp).

---

## How it works (for the curious)

Many video platforms serve video and audio as separate streams (called MPEG-DASH or HLS). Your browser plays them simultaneously, but they're stored as two files. This is very common on bilibili, which uses the `.m4s` container format.

StreamStitch:
1. Downloads both streams using **yt-dlp**
2. Optionally repairs bilibili's broken M4S headers (they prepend garbage bytes before the actual video data)
3. Merges them into one file using **FFmpeg** stream copy — no re-encoding means instant merging and zero quality loss

---

## Built with

- **[Rust](https://www.rust-lang.org/)** — the whole app, in one native program
- **[Slint](https://slint.dev/)** — the native user interface, with no browser inside
- **[yt-dlp](https://github.com/yt-dlp/yt-dlp)** — the download engine powering 1000+ sites
- **[FFmpeg](https://ffmpeg.org/)** — video/audio processing engine

---

## Contributing

Contributions are very welcome! Whether it's a bug report, a new feature, a translation, or a screenshot for the README — all help is appreciated.

See [CONTRIBUTING.md](CONTRIBUTING.md) for guidelines.

---

## Security

If you find a security vulnerability, please **do not** open a public issue. See [SECURITY.md](SECURITY.md) for responsible disclosure instructions.

---

## Disclaimer

StreamStitch is provided for **personal and educational use only**. You are responsible for complying with the terms of service of any website you download from, and with applicable copyright laws in your jurisdiction. The developer is not responsible for any misuse.

This project is not affiliated with bilibili, YouTube, or any other platform.

---

## License

MIT License — see [LICENSE](LICENSE) for details.

The user interface is made with [Slint](https://slint.dev/), used under its royalty-free license.

Both **yt-dlp** (Unlicense) and **FFmpeg** (GPL/LGPL) are bundled in the installer. FFmpeg source code is available at [ffmpeg.org](https://ffmpeg.org/).
