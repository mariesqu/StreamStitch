# StreamStitch

**The easiest way to download and save videos from 1000+ websites — no command line needed.**

StreamStitch is a free, open-source desktop app for Windows, macOS, and Linux. Paste one link or several, and get single, fully playable video files. It also joins separate video and audio files (especially useful for bilibili downloads).

> **[⬇ Download the latest version](https://github.com/mariesqu/StreamStitch/releases/latest)**

---

## What can it do?

| Feature | Description |
|---|---|
| **Download from 1000+ sites** | YouTube, bilibili, Twitter/X, TikTok, Reddit, Instagram, Twitch, and more |
| **Several at once** | Paste many links: two download at a time, and the others wait in the list |
| **Pick your quality** | Best available, 1080p, 720p or 480p, as MP4 or MKV, or audio-only MP3 |
| **Choose first** | See which qualities and languages a site offers, and their size, before you download |
| **Join video + audio** | Combine separate video and audio files into one, with no quality loss |
| **bilibili folders** | Join a whole download folder in one go; broken headers are repaired by themselves |
| **Sign-in videos** | Use your sign-in from Chrome, Firefox, Edge, Brave, or Opera for VIP/premium content |
| **Stays up to date** | One click gets the latest yt-dlp when a site stops working, with no new version of the app |
| **Light and dark** | Follows the theme of your system |

---

## Screenshots

Each row shows its video and its audio, and the file they become:

![The list with two downloads running, one waiting and one done](docs/window-dark.png)

**Choose…** shows what the site offers before anything is downloaded:

![Choosing a quality and a language for a video](docs/window-light.png)

---

## Installation

StreamStitch ships as a single installer — no Python, no command line, no extra software required. Everything is bundled inside. If you have version 1, install version 2 over it.

### Windows

1. Go to the **[Releases page](https://github.com/mariesqu/StreamStitch/releases/latest)**
2. Download **`StreamStitch_2.0.0_x64-setup.exe`** (or the `.msi` file)
3. Run the installer — Windows may show a SmartScreen warning (click **"More info" → "Run anyway"**)
4. Launch StreamStitch from your Start Menu

> **Note on the SmartScreen warning:** This appears because the app isn't code-signed yet. It's safe — the source code is fully open and auditable right here. We're working on getting a signing certificate.

### macOS

1. Go to the **[Releases page](https://github.com/mariesqu/StreamStitch/releases/latest)**
2. Download **`StreamStitch_2.0.0_x64.dmg`** (Intel) or **`StreamStitch_2.0.0_aarch64.dmg`** (Apple Silicon / M1/M2/M3)
3. Open the `.dmg` and drag StreamStitch to your Applications folder
4. On first launch, right-click the app → **Open** (macOS Gatekeeper will ask for confirmation the first time)

> StreamStitch needs macOS 12 (Monterey) or later.

> **Not sure which Mac you have?** Click the Apple menu → "About This Mac". If it says "Apple M1/M2/M3" download the `aarch64` version. Otherwise download `x64`.

### Linux

1. Go to the **[Releases page](https://github.com/mariesqu/StreamStitch/releases/latest)**
2. Download the right package for your distribution:
   - **Ubuntu / Debian / Mint:** `StreamStitch_2.0.0_amd64.deb`
   - **Fedora / openSUSE / RHEL 10:** `StreamStitch-2.0.0-1.x86_64.rpm`
   - **Any distro (AppImage):** `StreamStitch_2.0.0_amd64.AppImage`
3. Install it:
   ```bash
   # Debian/Ubuntu
   sudo apt install ./StreamStitch_2.0.0_amd64.deb

   # Fedora
   sudo dnf install ./StreamStitch-2.0.0-1.x86_64.rpm

   # AppImage (no install needed — just run it)
   chmod +x StreamStitch_2.0.0_amd64.AppImage
   ./StreamStitch_2.0.0_amd64.AppImage
   ```

---

## How to use it

The window is a list. Everything you save or join is a row in it, with its video and its audio. Click a row to open it. Two rows run at a time, the others wait their turn.

### Download a video from any website

1. Copy a video URL from any supported site (YouTube, bilibili, TikTok, etc.) and paste it into the box at the top. Several links at once work too.
2. Pick your usual **quality and format** next to it, such as "1080p, MP4" or "Audio, MP3".
3. Click **Save**. Or click **Choose…** to see first which qualities and languages the site offers, and their size.
4. When it is done, click **Show file**.

Videos go to your Downloads folder. **Settings** at the bottom changes that.

If two links in the list have the same title, the second file is numbered. If a file with that name was there from before, the row says so and nothing is downloaded.

**For VIP / premium content:** Open **Settings** and pick the browser you're logged in with. If a video needs it, its row also offers this by itself.

---

### Join a video and an audio file

Use this when you already have separate video and audio files (common with bilibili `.m4s` downloads).

1. Click **Join**, then **Two files…**
2. Choose the **video file** (.m4s, .mp4, .mkv, .webm, etc.) and the **audio file** (.m4s, .m4a, .mp3, .aac, etc.)
3. Change the name or place of the new file if you like
4. Click **Join files**

---

### Join a whole bilibili download folder

1. Click **Join**, then **A bilibili folder…**, and select your bilibili cache folder
2. The app finds all video+audio pairs and lists them
3. Click the **Join** button in that row. The videos go to `merged_output` inside the folder, unless you change it

If one video fails, the others go on. Videos with the same title are numbered.

**Where is my bilibili cache?**
- **Windows:** `C:\Users\YourName\AppData\Local\com.bilibili.app\download`
- **Android:** `/Android/data/tv.danmaku.bili/download` (transfer to PC first)

---

### Update yt-dlp

yt-dlp is the part that knows the websites, and it changes more often than StreamStitch. Click **Update** at the bottom of the window to get its latest version. The next download uses it, with no restart. The version in use is shown next to the button. If something is being saved, the update waits for it.

The update comes from [yt-dlp's releases on GitHub](https://github.com/yt-dlp/yt-dlp/releases) and is checked before it is used. If anything goes wrong, or you cancel, the version you had stays in use. FFmpeg is not updated.

The new yt-dlp is a copy of its own, and the installed app is not changed:
- **Windows:** `%LOCALAPPDATA%\StreamStitch\updates\yt-dlp.exe`
- **macOS:** `~/Library/Application Support/StreamStitch/updates/yt-dlp`
- **Linux:** `~/.local/share/StreamStitch/updates/yt-dlp`

StreamStitch uses this copy or the one it came with, whichever is newer. Uninstalling StreamStitch leaves the copy, and your settings in `StreamStitch/settings.json` in the configuration folder of your system: delete them to remove them.

---

## Supported websites

StreamStitch works with any site that yt-dlp supports — that's over 1,000 websites, including:

**Video:** YouTube, bilibili, TikTok, Twitter/X, Reddit, Vimeo, Dailymotion, Twitch, Niconico, Youku, iQIYI, Netflix (with cookies), and hundreds more.

**Audio:** SoundCloud, Bandcamp, Mixcloud, and others.

Full list: [yt-dlp supported sites](https://github.com/yt-dlp/yt-dlp/blob/master/supportedsites.md)

---

## Troubleshooting

### "yt-dlp is missing" or "ffmpeg is missing"

Both tools are bundled inside the installer and should work automatically. If you see this error, try reinstalling StreamStitch. For yt-dlp, **Update** at the bottom of the window also installs it. Make sure you downloaded the correct version for your operating system.

### Bilibili 1080p shows low quality or fails

Open **Settings** and select the browser where you're logged into bilibili. High-quality downloads (1080p+) require a bilibili account, and the highest quality (1080p60 / 4K) requires a VIP subscription.

### Windows SmartScreen blocks the installer

Click **"More info"** and then **"Run anyway"**. The warning appears because the app isn't code-signed with a commercial certificate yet. The source code is fully open — you can review it yourself.

### macOS says "app is damaged" or won't open

Open Terminal and run:
```bash
xattr -rd com.apple.quarantine /Applications/StreamStitch.app
```
This removes the quarantine flag macOS adds to unsigned apps downloaded from the internet.

### Download is slow or a site stopped working

Websites change, and yt-dlp (the download engine) releases frequent updates to keep up. Click **Update** at the bottom of the window, then try again. See [Update yt-dlp](#update-yt-dlp).

---

## How it works (for the curious)

Many video platforms serve video and audio as separate streams (called MPEG-DASH or HLS). Your browser plays them simultaneously, but they're stored as two files. This is very common on bilibili, which uses the `.m4s` container format.

StreamStitch:
1. Downloads both streams using **yt-dlp**
2. Repairs bilibili's broken M4S headers (they prepend garbage bytes before the actual video data)
3. Merges them into one file using **FFmpeg** stream copy — no re-encoding means instant merging and zero quality loss

---

## Built with

- **[Rust](https://www.rust-lang.org/)** — the whole app, in one native program
- **[Slint](https://slint.dev/)** — the native user interface, with no browser inside
- **[yt-dlp](https://github.com/yt-dlp/yt-dlp)** — the download engine powering 1000+ sites
- **[FFmpeg](https://ffmpeg.org/)** — video/audio processing engine

---

## Contributing

Contributions are very welcome! Whether it's a bug report, a new feature, or a translation — all help is appreciated.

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

<a href="https://slint.dev"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-dark.svg"><img alt="Made with Slint" src="https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-light.svg" height="60"></picture></a>

Both **yt-dlp** (Unlicense) and **FFmpeg** (GPL/LGPL) are bundled in the installer. FFmpeg source code is available at [ffmpeg.org](https://ffmpeg.org/).
