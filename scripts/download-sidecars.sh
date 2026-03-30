#!/bin/bash
# Download yt-dlp and FFmpeg sidecar binaries for the target platform.
# Usage: ./download-sidecars.sh <target-triple>
# Example: ./download-sidecars.sh x86_64-pc-windows-msvc

set -e

TARGET="${1:-x86_64-pc-windows-msvc}"
BIN_DIR="src-tauri/binaries"
mkdir -p "$BIN_DIR"

echo "Downloading sidecars for target: $TARGET"

# --- yt-dlp ---
YTDLP_VERSION="2024.12.23"
case "$TARGET" in
  x86_64-pc-windows-msvc)
    YTDLP_URL="https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe"
    YTDLP_FILE="$BIN_DIR/yt-dlp-${TARGET}.exe"
    ;;
  x86_64-apple-darwin | aarch64-apple-darwin)
    YTDLP_URL="https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos"
    YTDLP_FILE="$BIN_DIR/yt-dlp-${TARGET}"
    ;;
  x86_64-unknown-linux-gnu)
    YTDLP_URL="https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux"
    YTDLP_FILE="$BIN_DIR/yt-dlp-${TARGET}"
    ;;
  *)
    echo "Unsupported target: $TARGET"
    exit 1
    ;;
esac

if [ ! -f "$YTDLP_FILE" ] || [ ! -s "$YTDLP_FILE" ]; then
  echo "Downloading yt-dlp..."
  curl -L -o "$YTDLP_FILE" "$YTDLP_URL"
  chmod +x "$YTDLP_FILE" 2>/dev/null || true
  echo "yt-dlp downloaded: $YTDLP_FILE"
else
  echo "yt-dlp already exists: $YTDLP_FILE"
fi

# --- FFmpeg ---
case "$TARGET" in
  x86_64-pc-windows-msvc)
    FFMPEG_URL="https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip"
    FFMPEG_FILE="$BIN_DIR/ffmpeg-${TARGET}.exe"
    if [ ! -f "$FFMPEG_FILE" ] || [ ! -s "$FFMPEG_FILE" ]; then
      echo "Downloading FFmpeg for Windows..."
      TMPDIR=$(mktemp -d)
      curl -L -o "$TMPDIR/ffmpeg.zip" "$FFMPEG_URL"
      unzip -j "$TMPDIR/ffmpeg.zip" "*/bin/ffmpeg.exe" -d "$TMPDIR"
      mv "$TMPDIR/ffmpeg.exe" "$FFMPEG_FILE"
      rm -rf "$TMPDIR"
      echo "FFmpeg downloaded: $FFMPEG_FILE"
    else
      echo "FFmpeg already exists: $FFMPEG_FILE"
    fi
    ;;
  x86_64-apple-darwin | aarch64-apple-darwin)
    FFMPEG_FILE="$BIN_DIR/ffmpeg-${TARGET}"
    if [ ! -f "$FFMPEG_FILE" ] || [ ! -s "$FFMPEG_FILE" ]; then
      echo "Downloading FFmpeg for macOS..."
      TMPDIR=$(mktemp -d)
      curl -L -o "$TMPDIR/ffmpeg.zip" "https://evermeet.cx/ffmpeg/getrelease/zip"
      unzip "$TMPDIR/ffmpeg.zip" -d "$TMPDIR"
      mv "$TMPDIR/ffmpeg" "$FFMPEG_FILE"
      chmod +x "$FFMPEG_FILE"
      rm -rf "$TMPDIR"
      echo "FFmpeg downloaded: $FFMPEG_FILE"
    else
      echo "FFmpeg already exists: $FFMPEG_FILE"
    fi
    ;;
  x86_64-unknown-linux-gnu)
    FFMPEG_FILE="$BIN_DIR/ffmpeg-${TARGET}"
    if [ ! -f "$FFMPEG_FILE" ] || [ ! -s "$FFMPEG_FILE" ]; then
      echo "Downloading FFmpeg for Linux..."
      TMPDIR=$(mktemp -d)
      curl -L -o "$TMPDIR/ffmpeg.tar.xz" "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-linux64-gpl.tar.xz"
      tar xf "$TMPDIR/ffmpeg.tar.xz" -C "$TMPDIR"
      FFMPEG_BIN=$(find "$TMPDIR" -name "ffmpeg" -type f | head -1)
      mv "$FFMPEG_BIN" "$FFMPEG_FILE"
      chmod +x "$FFMPEG_FILE"
      rm -rf "$TMPDIR"
      echo "FFmpeg downloaded: $FFMPEG_FILE"
    else
      echo "FFmpeg already exists: $FFMPEG_FILE"
    fi
    ;;
esac

echo "Done! Sidecar binaries are in $BIN_DIR"
ls -lh "$BIN_DIR"
