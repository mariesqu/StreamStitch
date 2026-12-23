# Contributing to StreamStitch

Thank you for taking the time to contribute! All types of contributions are welcome — bug reports, feature requests, code, documentation, and translations.

---

## Reporting bugs

Before opening an issue, please:

1. Check if the bug has already been reported in [Issues](https://github.com/mariesqu/StreamStitch-/issues)
2. Make sure you're using the latest release
3. Include in your report:
   - Your OS and version (e.g. Windows 11, macOS Ventura, Ubuntu 22.04)
   - What you were trying to do
   - What happened vs. what you expected
   - Any error messages shown in the log (open the row, then "Show log")

---

## Requesting features

Open an issue with the label `enhancement`. Describe what you'd like and why it would be useful.

---

## Contributing code

### Prerequisites

- [Rust](https://rustup.rs/) (stable, 1.95 or later)
- **Linux only:** the packages that `.github/workflows/build.yml` installs

### Setup

```bash
git clone https://github.com/mariesqu/StreamStitch-.git
cd StreamStitch-
cargo run
```

A development build uses the `yt-dlp` and `ffmpeg` on your `PATH`.

### Building the installers

Install the packagers, once:

```bash
cargo install --locked cargo-packager@0.11.8
cargo install --locked cargo-generate-rpm@0.21.1   # Linux only
```

On Linux, also install the packages that `.github/workflows/release.yml` installs: some of them go into the AppImage.

Then download the tools that go into the installers, for your platform:

```bash
bash scripts/download-sidecars.sh x86_64-pc-windows-msvc   # Windows
bash scripts/download-sidecars.sh x86_64-apple-darwin       # macOS Intel
bash scripts/download-sidecars.sh aarch64-apple-darwin       # macOS Apple Silicon
bash scripts/download-sidecars.sh x86_64-unknown-linux-gnu  # Linux
```

Last, build the packages with the same target. They end up in `dist/`:

```bash
bash scripts/package.sh aarch64-apple-darwin
```

### Running tests

```bash
cargo test
```

To look at the window without starting the app:

```bash
mkdir -p target/pictures
PICTURES=target/pictures cargo test --bin streamstitch pictures -- --ignored
```

### Code style

- `cargo fmt` and `cargo clippy --all-targets` must pass with no warnings
- **Slint:** colours and text sizes come from `theme.slint`; components never name their own
- No additional dependencies without discussion — keep the bundle lean

### Pull request checklist

- [ ] `cargo test` passes
- [ ] `cargo clippy` has no warnings
- [ ] `cargo fmt --check` passes
- [ ] Changes are scoped to the described purpose (no unrelated refactors)

---

## Project structure

```
src/core/               # M4S repair, cache scanner, tool lookup, child processes
src/engine/             # Download, merge and batch merge; no user interface code
src/ui/                 # The window: controller, file dialogs, tests
src/ui/slint/           # Its layout, controls and theme
resources/icons/        # App icons
packaging/              # Installer templates
legacy/                 # Original Python/Tkinter prototype
scripts/                # Build helper scripts
```

---

## License

By contributing, you agree that your contributions will be licensed under the MIT License.
