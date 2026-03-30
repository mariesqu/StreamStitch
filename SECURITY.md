# Security Policy

## Supported versions

| Version | Supported |
|---|---|
| 1.x (latest) | ✅ |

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

The primary security surface is the bundled yt-dlp and FFmpeg binaries. These are downloaded from their official release pages and are not modified.
