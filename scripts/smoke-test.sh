#!/usr/bin/env bash
# Install the packages in dist/ on this system, run the tools inside them and
# start the app. For the release workflow: it changes the system it runs on.
# Usage: scripts/smoke-test.sh <target-triple>
set -euo pipefail

die() { echo "error: $*" >&2; exit 1; }

[ "${CI:-}" = true ] || die "this installs packages, so it only runs in CI"
TARGET="${1:-}"
cd "$(dirname "$0")/.."
DIST="$PWD/dist"

tools_run() { # tools_run <folder>
  "$1/yt-dlp${2:-}" --version
  "$1/ffmpeg${2:-}" -version | head -n 1
}

stays_open() { # stays_open <command...>
  "$@" &
  local app=$!
  sleep 10
  kill -0 "$app" 2>/dev/null || die "the app did not stay open: $*"
  kill "$app" 2>/dev/null || true
  wait "$app" 2>/dev/null || true
  echo "The app runs: $*"
}

case "$TARGET" in
  *-apple-darwin)
    MOUNT="$(mktemp -d)"
    hdiutil attach -nobrowse -readonly -mountpoint "$MOUNT" "$DIST"/*.dmg
    cp -R "$MOUNT/StreamStitch.app" "$RUNNER_TEMP/"
    hdiutil detach "$MOUNT"
    APP="$RUNNER_TEMP/StreamStitch.app"
    codesign --verify --deep --strict "$APP"
    tools_run "$APP/Contents/Resources/bin"
    stays_open "$APP/Contents/MacOS/streamstitch"
    ;;
  x86_64-unknown-linux-gnu)
    sudo apt-get install -y xvfb rpm "$DIST"/*.deb
    tools_run /usr/libexec/streamstitch/bin
    stays_open xvfb-run -a streamstitch
    # The AppImage has to do without the packages of the deb.
    sudo apt-get remove -y stream-stitch
    stays_open xvfb-run -a "$DIST"/*.AppImage --appimage-extract-and-run
    # This system cannot install an rpm, so only look inside.
    rpm -qp --requires "$DIST"/*.rpm
    for file in /usr/bin/streamstitch /usr/libexec/streamstitch/bin/{yt-dlp,ffmpeg}; do
      rpm -qlp "$DIST"/*.rpm | grep -qx "$file" || die "$file is not in the rpm"
    done
    ;;
  x86_64-pc-windows-msvc)
    # Without this, Git Bash takes `/S` for a path.
    export MSYS2_ARG_CONV_EXCL='*'
    "$DIST"/*-setup.exe /S
    APP="$(cygpath -u "$LOCALAPPDATA")/StreamStitch"
    for _ in $(seq 30); do [ -f "$APP/uninstall.exe" ] && break; sleep 2; done
    ls -R "$APP"
    tools_run "$APP/bin" .exe
    stays_open "$APP/streamstitch.exe"
    "$APP/uninstall.exe" /S
    msiexec.exe /i "$(cygpath -w "$DIST"/*.msi)" /qn /norestart /l*v msi.log || { tail -40 msi.log; die "the msi does not install"; }
    APP="$(cygpath -u "$PROGRAMFILES")/StreamStitch"
    ls -R "$APP"
    tools_run "$APP/bin" .exe
    stays_open "$APP/streamstitch.exe"
    ;;
  *) die "unsupported target '$TARGET'" ;;
esac
