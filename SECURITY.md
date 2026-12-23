# Security Policy

## Supported versions

| Version | Supported |
|---|---|
| 2.x (latest) | ✅ |
| 1.x | ❌ |

## Reporting a vulnerability

**Please do not report security vulnerabilities through public GitHub issues.**

If you discover a security vulnerability in StreamStitch, please email the maintainer directly. You can find contact information in the GitHub profile.

Include:
- A description of the vulnerability
- Steps to reproduce it
- The potential impact
- Any suggested fix (optional)

You can expect an acknowledgment within 48 hours and a resolution timeline within 7 days for confirmed issues.

## Scope

StreamStitch is a local desktop application. It:
- Does **not** have a backend server
- Does **not** collect or transmit any user data
- Does **not** store credentials — browser cookies are accessed read-only via yt-dlp's built-in mechanism
- All processing happens entirely on your machine
- Contacts GitHub by itself **only** when you press **Update yt-dlp**. It never looks for updates on its own. Downloads are made by yt-dlp, which contacts the site of the URL you give it

An update of yt-dlp comes from its official releases, over HTTPS. It is used only when its SHA-256 matches the one in the release's `SHA2-256SUMS` and it runs and reports the expected version. The checksum and the file come from the same release, so this finds a damaged download, not a compromised release: the signature of `SHA2-256SUMS` is not checked.

The primary security surface is the yt-dlp and FFmpeg binaries, bundled or updated. These are downloaded from their official release pages and are not modified.
