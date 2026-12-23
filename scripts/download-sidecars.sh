#!/usr/bin/env bash
# Download the yt-dlp and ffmpeg that are shipped inside the packages.
# Usage: scripts/download-sidecars.sh <target-triple>
# They go to binaries/<target-triple>/. Delete that folder to get newer ones.
set -euo pipefail

TARGET="${1:-}"
YTDLP_BASE="https://github.com/yt-dlp/yt-dlp/releases/latest/download"
BTBN_BASE="https://github.com/BtbN/FFmpeg-Builds/releases/download/latest"
# Static, signed macOS builds for both processors.
MACOS_BASE="https://ffmpeg.martin-riedl.de/redirect/latest/macos"

EXE=""
case "$TARGET" in
  x86_64-pc-windows-msvc)
    EXE=".exe"
    YTDLP_URL="$YTDLP_BASE/yt-dlp.exe"
    FFMPEG_URL="$BTBN_BASE/ffmpeg-master-latest-win64-gpl.zip"
    ;;
  x86_64-apple-darwin)
    YTDLP_URL="$YTDLP_BASE/yt-dlp_macos"
    FFMPEG_URL="$MACOS_BASE/amd64/release/ffmpeg.zip"
    ;;
  aarch64-apple-darwin)
    YTDLP_URL="$YTDLP_BASE/yt-dlp_macos"
    FFMPEG_URL="$MACOS_BASE/arm64/release/ffmpeg.zip"
    ;;
  x86_64-unknown-linux-gnu)
    YTDLP_URL="$YTDLP_BASE/yt-dlp_linux"
    FFMPEG_URL="$BTBN_BASE/ffmpeg-master-latest-linux64-gpl.tar.xz"
    ;;
  *)
    echo "Unsupported target: '$TARGET'" >&2
    echo "Usage: $0 x86_64-pc-windows-msvc|x86_64-apple-darwin|aarch64-apple-darwin|x86_64-unknown-linux-gnu" >&2
    exit 1
    ;;
esac

cd "$(dirname "$0")/.."
BIN_DIR="binaries/$TARGET"
YTDLP="$BIN_DIR/yt-dlp$EXE"
FFMPEG="$BIN_DIR/ffmpeg$EXE"
mkdir -p "$BIN_DIR"

# On the same disk as the final files, so that moving them is all or nothing.
WORK="$(mktemp -d "$BIN_DIR/.download.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT

fetch() { # fetch <url> <file>
  echo "Downloading $1"
  # Gives up on a connection that stalls for a minute.
  curl -fL --retry 3 --connect-timeout 30 --speed-limit 1000 --speed-time 60 \
    --silent --show-error -o "$2" "$1"
}

extract_zip() { # extract_zip <file> <folder>
  if command -v unzip >/dev/null; then
    unzip -q "$1" -d "$2"
  else
    # Git Bash may have none, but the tar of Windows itself reads zip files.
    "$(cygpath -u "$SYSTEMROOT")/System32/tar.exe" -xf "$(cygpath -w "$1")" -C "$(cygpath -w "$2")"
  fi
}

# Files are moved into place only when complete, so an interrupted run is
# never taken for a finished one.
if [ -s "$YTDLP" ]; then
  echo "Already there: $YTDLP"
else
  fetch "$YTDLP_URL" "$WORK/yt-dlp"
  chmod +x "$WORK/yt-dlp"
  mv "$WORK/yt-dlp" "$YTDLP"
fi

if [ -s "$FFMPEG" ]; then
  echo "Already there: $FFMPEG"
else
  fetch "$FFMPEG_URL" "$WORK/archive"
  mkdir "$WORK/ffmpeg"
  case "$FFMPEG_URL" in
    *.zip) extract_zip "$WORK/archive" "$WORK/ffmpeg" ;;
    *) tar -xJf "$WORK/archive" -C "$WORK/ffmpeg" ;;
  esac
  FOUND="$(find "$WORK/ffmpeg" -type f -name "ffmpeg$EXE")"
  if [ ! -f "$FOUND" ]; then
    echo "Expected one ffmpeg$EXE in $FFMPEG_URL, found: '$FOUND'" >&2
    exit 1
  fi
  chmod +x "$FOUND"
  mv "$FOUND" "$FFMPEG"
fi

ls -lh "$BIN_DIR"
