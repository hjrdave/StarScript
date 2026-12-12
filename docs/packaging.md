# Packaging

How the installable packages are built and laid out (ADR 0008). The config is
`[package.metadata.packager]` in `apps/desktop/Cargo.toml`. Files it uses are in
`apps/desktop/packaging/`.

## Icons

There are two SVGs in `apps/desktop/packaging/`:

- `StarScript_Logo.svg` is the bare logo, used on the Home and Credits screens.
- `StarScript_AppIcon.svg` is the app icon: the logo on a dark rounded-square tile, on a
  1024 px canvas with the tile inset 100 px each side (Apple's macOS icon grid), so it sits
  in the Dock at the same size as other apps. It is embedded for the window icon (what the
  Dock shows under `cargo run` on macOS) and the files in `packaging/icons/` are rendered
  from it, with no extra padding, with:

```sh
cargo run -p starscript-desktop --example gen_icons -- apps/desktop/packaging/icons
```

No `.icns` is checked in; `cargo packager` builds the macOS icon from the PNGs. The Dock,
Finder and Windows taskbar rendering has not been checked on a real machine.

## Building

```sh
cargo install cargo-packager --version 0.11.8 --locked
scripts/fetch-apprun.sh                           # Linux, once: see below
cd apps/desktop
cargo packager --release --formats deb,appimage   # Linux
cargo packager --release --formats nsis           # Windows
cargo packager --release --formats dmg            # macOS (arm64)
```

Packages land in `target/packages/`. Each OS builds only its own formats. The nightly
workflow (`.github/workflows/nightly.yml`) builds all of them, installs each one, opens
a Map file with it, and uploads the packages with SHA-256 checksums. When a scheduled run fails,
it opens a `bug` issue labelled `ready-for-agent` (or comments on the one already open), and the
next passing run closes it.

On Linux, run `scripts/fetch-apprun.sh` before building the AppImage. cargo-packager 0.11.8 would
put its AppRun in the AppDir with mode 0744, and the appimagetool it downloads refuses that
(#1127). The script puts a checksummed copy with mode 0755 where cargo-packager looks first.

Every package is unsigned (amended ADR 0008). The macOS binary carries only the linker's
ad-hoc signature.

## Releases

Pushing a `vX.Y.Z` tag builds, checksums and publishes a GitHub Release with the packages,
`SHA256SUMS.txt` and the `latest.json` feed the app's update check reads. The workflow is
drafted in `docs/release/release.yml` (automated runs can't edit `.github/`, so the author
copies it to `.github/workflows/release.yml`). The notes template, which explains the
Gatekeeper and SmartScreen first-launch warnings, is `docs/release/release-notes-template.md`.
To build and test the macOS app locally without a tag, see `docs/release/macos-local-build.md`.

### Checking a download

The packages are unsigned (ADR 0008), and `SHA256SUMS.txt` comes from the same release, so
the checksums alone can't tell a tampered release from a real one. The release workflow also
records a GitHub build provenance attestation for every package: a signed statement that this
repository's `release.yml` built the file from the release's tag. To check a downloaded
package with the GitHub CLI:

```sh
gh attestation verify <downloaded package> --repo hjrdave/StarScript
```

It prints the workflow and tag that built the file, or fails if the file was changed or
built anywhere else. An attestation isn't a code signature: Gatekeeper and SmartScreen still
warn on first launch.

## Install layout

The repo's `assets/` (the built-in Asset packs and fonts) is copied read-only into each
package. `starscript_core::asset::assets_dir` is the only code that knows where it goes:

| Package | Binary | Assets |
| --- | --- | --- |
| Windows (NSIS, per-user) | `%LOCALAPPDATA%\StarScript\starscript.exe` | `…\StarScript\assets\` |
| macOS (DMG) | `StarScript.app/Contents/MacOS/starscript` | `…/Contents/Resources/assets/` |
| Linux (.deb, AppImage) | `/usr/bin/starscript` | `/usr/lib/starscript/assets/` |

From a source checkout (`cargo run`, tests) it falls back to the repo's `assets/`. A release
build does that only while the binary is inside the checkout (`cargo run --release`), so a
packaged binary never reads the build machine's path.
`STARSCRIPT_ASSETS_DIR` overrides all of these.

`LICENSE` sits beside `assets/` in every package. It is a plain file, not a license the
installer or DMG asks the user to accept.

User packs and settings do not belong here. They go in the platform data and config
folders.

## `.ssmap` file association

| OS | How it's registered | How the file reaches the app |
| --- | --- | --- |
| Windows | NSIS writes `HKCU\Software\Classes\.ssmap` → ProgID `StarScript.Map`, whose open command is `starscript.exe "%1"` | command-line argument |
| Linux | The `.desktop` file has `MimeType=application/x-starscript-map;` and `Exec=… %F`. `packaging/linux/starscript.xml` defines the MIME type (installed to `/usr/share/mime/packages/`) | command-line argument |
| macOS | `packaging/macos/Info.plist` declares the `io.github.hjrdave.starscript-map` UTI for `.ssmap` and claims it as its editor (`CFBundleDocumentTypes`) | an open-documents Apple Event, **not handled yet** (below) |

`main.rs` passes the first non-flag argument to `DesktopApp::open_path` after startup.

An AppImage registers nothing by itself. Integration tools such as AppImageLauncher or Gear
Lever pick up its `.desktop` file and MIME XML.

### Known gap: opening from Finder on macOS

Finder launches the app without the file as an argument. It sends the file through
`application:openURLs:` on the `NSApplicationDelegate`. winit 0.30, used by eframe 0.36,
does not expose that event. Its docs say to register your own delegate with `objc2`,
which needs `unsafe`, and the workspace forbids `unsafe`. Until that is decided, macOS
registers the type and launches the app on a double-click, but the app opens a blank
Map. `open -a "StarScript" --args file.ssmap` and running the binary with a
path both work.
