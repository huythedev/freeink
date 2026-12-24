# <img src="assets/app.svg" width="36" height="36" alt=""> FreeInk

Write by hand, annotate PDFs and print your notes. FreeInk is a free, open-source notebook for Windows and Mac. It saves your work locally and works offline without an account.

**[Download for Windows](https://github.com/huythedev/freeink/releases/download/v1.12.1/FreeInk-1.12.1-setup.exe) · [Download for Mac](https://github.com/huythedev/freeink/releases/download/v1.12.1/FreeInk-1.12.1-rust-macos-arm64.pkg) · [Performance](https://huythedev.com/freeink/performance.html) · [User guide](https://huythedev.com/freeink/guide.html?lang=en) · [Hướng dẫn tiếng Việt](https://huythedev.com/freeink/guide.html?lang=vi)**

[![A physics notebook in FreeInk with handwriting, highlighted text and a diagram](https://raw.githubusercontent.com/huythedev/freeink/gh-pages/assets/freeink-editor.png)](https://huythedev.com/freeink/#preview)

- **Write and sketch.** Use a pressure-sensitive pen, highlight along the words of a PDF or move a diagram with the lasso.
- **Work on a PDF.** Add ink, press Enter below a question to make room for your answer, and export a copy that keeps the original text and vector graphics.
- **Edit Word files.** Open a `.docx` as a note, type and write by hand in it, and save it back. The ink belongs to the text around it, and Word can edit it.
- **Print with a preview.** Choose the pages, the paper and the printer. Wide pages turn by themselves.
- **Keep your notes safe.** FreeInk copies all notes once a day, also to a USB drive or a cloud folder if you like. If the library is damaged, it opens the newest good copy. To switch computers, save a `.freeink` file or back up every notebook.

## Get started with [FreeInk 1.12.1](https://github.com/huythedev/freeink/releases/tag/v1.12.1)

On Windows 10/11 x64, run the installer. To use FreeInk without installing it, open the [portable EXE](https://github.com/huythedev/freeink/releases/download/v1.12.1/FreeInk-1.12.1-rust-windows-x64.exe). On a Mac with Apple silicon, install the PKG. The current downloads are [unsigned](docs/CODE-SIGNING.md). In the app, press **?** at the lower left for a short tour of its features.

Already using FreeInk? [Move your notes from an older version](https://huythedev.com/freeink/upgrade.html) or [see what changed](https://huythedev.com/freeink/changelog.html).

## Build from source

With [Rust](https://rustup.rs/) installed, run these commands from the repository root.

```sh
cd freeink-rs
cargo run --release -p freeink-app
```

[Developer guide](docs/DEVELOPING.md) · [Manual](docs/MANUAL.md) · [Releases](https://github.com/huythedev/freeink/releases) · [Report a bug](https://github.com/huythedev/freeink/issues) · [MIT license](LICENSE)

Word files are laid out with [BetterOffice](https://crates.io/crates/betteroffice-docx-edit) (Apache-2.0).
