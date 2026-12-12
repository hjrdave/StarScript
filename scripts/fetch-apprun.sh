#!/usr/bin/env bash
# Puts cargo-packager's AppRun in its tools folder with mode 0755, before `cargo packager
# --formats appimage` runs (#1127). Linux x86_64 only.
#
#   scripts/fetch-apprun.sh
#
# cargo-packager 0.11.8 downloads AppRun with mode 0764 and copies it into the AppDir, where the
# umask makes it 0744. appimagetool, which cargo-packager takes from a "continuous" release, has
# refused an AppRun that others can't execute since about 1 Dec 2026, so no AppImage was built.
# cargo-packager only downloads a tool that isn't there yet, so a copy put here first is used.
set -euo pipefail

url=https://github.com/tauri-apps/binary-releases/releases/download/apprun-old/AppRun-x86_64
sha256=f30140a43a0a59e46db21bdefdf749b9e9f2c6946e92afabbacf98b8ae73fb4f

# cargo-packager's tools folder: `dirs::cache_dir()/.cargo-packager`, then `AppImage/`.
tools="${XDG_CACHE_HOME:-$HOME/.cache}/.cargo-packager/AppImage"
apprun="$tools/AppRun-x86_64"
mkdir -p "$tools"

tmp="$(mktemp)"
trap 'rm -f "$tmp"' EXIT
curl -fsSL --retry 3 -o "$tmp" "$url"
actual="$(sha256sum "$tmp" | cut -d' ' -f1)"
if [ "$actual" != "$sha256" ]; then
  echo "AppRun-x86_64 has SHA-256 $actual, expected $sha256" >&2
  exit 1
fi
install -m 0755 "$tmp" "$apprun"
echo "AppRun ready at $apprun (mode 0755)"
