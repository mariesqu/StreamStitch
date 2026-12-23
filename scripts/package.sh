#!/usr/bin/env bash
# Build StreamStitch and make the packages of one platform in dist/.
# Usage: scripts/package.sh <target-triple>
# Run scripts/download-sidecars.sh <target-triple> first. It also needs
#   cargo install --locked cargo-packager@0.11.8
#   cargo install --locked cargo-generate-rpm@0.21.1   (Linux only)
# The package settings are in Cargo.toml, under [package.metadata].
set -euo pipefail

die() { echo "error: $*" >&2; exit 1; }

TARGET="${1:-}"
EXE=""
case "$TARGET" in
  x86_64-pc-windows-msvc) HOSTS="MINGW* MSYS*" FORMATS="nsis,wix" EXE=".exe" ;;
  x86_64-apple-darwin | aarch64-apple-darwin) HOSTS="Darwin" FORMATS="app,dmg" ;;
  x86_64-unknown-linux-gnu) HOSTS="Linux" FORMATS="deb,appimage" ;;
  *) die "unsupported target '$TARGET' (usage: $0 <target-triple>)" ;;
esac

# The installers can only be made on their own system.
HOST_OK=""
set -f
for h in $HOSTS; do
  # shellcheck disable=SC2254 # $h is a pattern
  case "$(uname -s)" in $h) HOST_OK=1 ;; esac
done
set +f
[ -n "$HOST_OK" ] || die "$TARGET cannot be packaged on $(uname -s)"

cd "$(dirname "$0")/.."

for tool in yt-dlp ffmpeg; do
  [ -s "binaries/$TARGET/$tool$EXE" ] ||
    die "binaries/$TARGET/$tool$EXE is missing, run: scripts/download-sidecars.sh $TARGET"
done
cargo packager --version >/dev/null 2>&1 ||
  die "cargo-packager is missing, run: cargo install --locked cargo-packager@0.11.8"
if [ "$HOSTS" = Linux ]; then
  cargo generate-rpm --version >/dev/null 2>&1 ||
    die "cargo-generate-rpm is missing, run: cargo install --locked cargo-generate-rpm@0.21.1"
fi

VERSION="$(cargo pkgid | sed 's/.*[#@]//')"
echo "Packaging StreamStitch $VERSION for $TARGET"

cargo build --release --locked --target "$TARGET"

# Cargo.toml takes everything in target/package/resources as resources, and
# on Linux the tools from target/package/linux.
WORK="target/package"
OUT="$WORK/out"
TOOLS="$WORK/resources/bin"
[ "$HOSTS" != Linux ] || TOOLS="$WORK/linux/bin"
rm -rf "$WORK"
mkdir -p "$WORK/resources" "$TOOLS" "$OUT" dist
for tool in yt-dlp ffmpeg; do
  cp "binaries/$TARGET/$tool$EXE" "$TOOLS/"
  chmod 755 "$TOOLS/$tool$EXE"
done

if [ "$TARGET" = x86_64-pc-windows-msvc ]; then
  # The exe needs the Visual C++ runtime, which a clean Windows does not have.
  # It cannot be linked in: Skia has no prebuilt library for that.
  VSWHERE="$(cygpath -u 'C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe')"
  VS="$("$VSWHERE" -latest -products '*' -property installationPath | tr -d '\r')"
  [ -n "$VS" ] || die "Visual Studio not found"
  CRT="$(find "$(cygpath -u "$VS")/VC/Redist/MSVC" -type d -path '*/x64/Microsoft.VC*.CRT' \
    -not -path '*onecore*' | sort -V | tail -n 1)"
  [ -n "$CRT" ] || die "Visual C++ runtime not found in $VS"
  cp "$CRT"/{msvcp140,vcruntime140,vcruntime140_1}.dll "$WORK/resources/"
fi

# Read by packaging/macos/sign-app.sh.
export STREAMSTITCH_APP="$OUT/StreamStitch.app"
# linuxdeploy must not strip: it would break yt-dlp, a PyInstaller file.
export NO_STRIP=true
# Lets linuxdeploy's plugins, AppImages themselves, run without FUSE.
export APPIMAGE_EXTRACT_AND_RUN=1

if [ "$HOSTS" = Linux ]; then
  # cargo-packager would download this file with too few permissions: the
  # AppImage tool refuses a start file that not everyone can run.
  CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/.cargo-packager/AppImage"
  mkdir -p "$CACHE"
  curl -fL --retry 3 --silent --show-error -o "$WORK/AppRun" \
    https://github.com/tauri-apps/binary-releases/releases/download/apprun-old/AppRun-x86_64
  echo "f30140a43a0a59e46db21bdefdf749b9e9f2c6946e92afabbacf98b8ae73fb4f  $WORK/AppRun" | sha256sum -c -
  chmod 755 "$WORK/AppRun"
  mv "$WORK/AppRun" "$CACHE/AppRun-x86_64"
fi

cargo packager --release --target "$TARGET" --packages streamstitch \
  --formats "$FORMATS" --out-dir "$OUT"

# Give the files the names they had in v1.0.0: the README links to them.
publish() { # publish <file made> <name in dist>
  [ -f "$OUT/$1" ] || die "$OUT/$1 was not made"
  mv -f "$OUT/$1" "dist/$2"
  echo "Made dist/$2"
}
case "$TARGET" in
  x86_64-pc-windows-msvc)
    publish "streamstitch_${VERSION}_x64-setup.exe" "StreamStitch_${VERSION}_x64-setup.exe"
    publish "streamstitch_${VERSION}_x64_en-US.msi" "StreamStitch_${VERSION}_x64_en-US.msi"
    ;;
  x86_64-apple-darwin)
    publish "StreamStitch_${VERSION}_x64.dmg" "StreamStitch_${VERSION}_x64.dmg"
    ;;
  aarch64-apple-darwin)
    publish "StreamStitch_${VERSION}_aarch64.dmg" "StreamStitch_${VERSION}_aarch64.dmg"
    ;;
  x86_64-unknown-linux-gnu)
    # Check that linuxdeploy left the tools alone.
    APPIMAGE="streamstitch_${VERSION}_x86_64.AppImage"
    [ -f "$OUT/$APPIMAGE" ] || die "$OUT/$APPIMAGE was not made"
    (cd "$OUT" && env -u APPIMAGE_EXTRACT_AND_RUN "./$APPIMAGE" \
      --appimage-extract 'usr/libexec/streamstitch/bin/*' >/dev/null)
    for tool in yt-dlp ffmpeg; do
      cmp "$TOOLS/$tool" "$OUT/squashfs-root/usr/libexec/streamstitch/bin/$tool" ||
        die "$tool was changed while making the AppImage"
    done

    cargo generate-rpm --target "$TARGET" --output "$OUT/streamstitch.rpm"

    publish "streamstitch_${VERSION}_amd64.deb" "StreamStitch_${VERSION}_amd64.deb"
    publish "$APPIMAGE" "StreamStitch_${VERSION}_amd64.AppImage"
    publish streamstitch.rpm "StreamStitch-${VERSION}-1.x86_64.rpm"
    ;;
esac
