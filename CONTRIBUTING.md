# Contributing

Thanks for helping! Bug reports, keyboard layouts, presets and launchers are all welcome.

## Setup

- **Windows (native):** Rust (MSVC toolchain), Node 20+, Visual Studio Build Tools.
  `npm ci`, then `npx tauri dev` (runs un-elevated) or `npx tauri build`.
- **Linux / WSL (cross-compile):** `rustup target add x86_64-pc-windows-msvc`,
  `cargo install cargo-xwin`, plus `clang lld llvm nsis`. Then
  `npm run build && cargo xwin build --release -p tachyon --target x86_64-pc-windows-msvc`.

Use `TACHYON_CONFIG_DIR` / `TACHYON_DATA_DIR` to run a test instance with its own
config, and `TACHYON_LOG=debug` for verbose logs (`%LOCALAPPDATA%\Tachyon\logs`).
Crashes are written to `crash.log` / `panic.log` in the same folder.

## Where things live

- Keymap behaviour, presets, config schema, fuzzy search, language detection:
  `crates/core` — please add a unit test (`cargo test -p tachyon-core`).
- Windows integration: `src-tauri/src` (one module per concern, see
  [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)).
- UI: `src/popup` (launchers) and `src/settings`.
- Keyboard drawings: `src/settings/keyboard/layouts.ts` — new layouts are easy to add.

## Guidelines

- Hook callbacks must stay fast and never block; send work to the dispatcher.
- Never let a panic or an empty slice reach a Win32 callback (it takes the process down).
- New config fields need a default and a doc comment (the doc comment becomes the JSON
  schema description), and an entry in [docs/CONFIG.md](docs/CONFIG.md).
- Keep the UI monochrome and English.
- `cargo fmt`, `cargo clippy`, `npm run typecheck` before sending a PR.
