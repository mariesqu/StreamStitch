#!/bin/sh
# cargo-packager runs this before it makes each package. By the time of the
# dmg the app is complete: give it an ad-hoc signature, without which an Apple
# Silicon Mac calls it damaged. The tools keep their own signatures: signing
# yt-dlp again the way cargo-packager does would stop it from loading Python.
set -eu
[ "$CARGO_PACKAGER_FORMAT" = dmg ] || exit 0

xattr -cr "$STREAMSTITCH_APP"
codesign --force --sign - "$STREAMSTITCH_APP"
codesign --verify --deep --strict "$STREAMSTITCH_APP"
