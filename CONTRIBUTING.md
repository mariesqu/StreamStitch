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
   - Any error messages shown in the log panel

---

## Requesting features

Open an issue with the label `enhancement`. Describe what you'd like and why it would be useful.

---

## Contributing code

### Prerequisites

- [Rust](https://rustup.rs/) (stable)
- [Node.js](https://nodejs.org/) 18+
- [Tauri CLI prerequisites](https://tauri.app/start/prerequisites/) for your OS

### Setup

```bash
git clone https://github.com/mariesqu/StreamStitch-.git
cd StreamStitch-
npm install
```

Download sidecar binaries for your platform:

```bash
bash scripts/download-sidecars.sh x86_64-pc-windows-msvc   # Windows
bash scripts/download-sidecars.sh x86_64-apple-darwin       # macOS Intel
bash scripts/download-sidecars.sh aarch64-apple-darwin       # macOS Apple Silicon
bash scripts/download-sidecars.sh x86_64-unknown-linux-gnu  # Linux
```

### Running in dev mode

```bash
npm run tauri dev
```

### Running tests

```bash
cd src-tauri && cargo test
```

### Code style

- **Rust:** `cargo clippy` must pass with no warnings
- **TypeScript:** Follow the existing patterns (SolidJS signals, typed IPC wrappers)
- No additional dependencies without discussion — keep the bundle lean

### Pull request checklist

- [ ] `cargo test` passes
- [ ] `cargo clippy` has no warnings
- [ ] `npm run build` succeeds
- [ ] Changes are scoped to the described purpose (no unrelated refactors)

---

## Project structure

```
src/                    # SolidJS frontend
  components/           # UI components
  lib/                  # Store, types, Tauri IPC wrappers
src-tauri/src/          # Rust backend
  commands/             # Tauri command handlers (IPC endpoints)
  m4s.rs                # Bilibili M4S header repair
  process.rs            # Subprocess management (yt-dlp, ffmpeg)
  cache_scanner.rs      # Bilibili cache directory walker
legacy/                 # Original Python/Tkinter prototype
scripts/                # Build helper scripts
```

---

## License

By contributing, you agree that your contributions will be licensed under the MIT License.
