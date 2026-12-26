# <img src="assets/app.svg" width="36" height="36" alt=""> FreeInk

**Website: https://freeink.huythedev.com/**

Write by hand, annotate PDFs and print your notes. FreeInk is a free, open-source notebook for Windows and Mac. It saves your work locally and works offline without an account.

**[Download FreeInk](https://freeink.huythedev.com/#download)** for Windows 10/11 x64 or a Mac with Apple silicon

[![A physics notebook in FreeInk with handwriting, highlighted text and a diagram](https://raw.githubusercontent.com/freeink-app/freeink/gh-pages/assets/freeink-editor.png)](https://freeink.huythedev.com/features.html)

## What it does

- **Write and sketch.** Use a pressure-sensitive pen, highlight along the words of a PDF or move a diagram with the lasso.
- **Work on a PDF.** Add ink, press Enter below a question to make room for your answer, and export a copy that keeps the original text and vector graphics.
- **Edit Word files.** Open a `.docx` as a note, type and write by hand in it, and save it back. Word can edit the ink.
- **Print with a preview.** Notes, PDFs and Word files: choose the pages, the paper and the printer.
- **Have the same notes on several computers,** if you like. [FreeInk Cloud](https://github.com/freeink-app/freeink-cloud) encrypts them before they leave your computer and goes through a server that you or somebody you know runs.
- **Keep your notes safe.** FreeInk copies all notes once a day, also to a USB drive or a cloud folder if you like.

## Learn more

| | English | Tiếng Việt |
| --- | --- | --- |
| See it in motion | [Feature tour](https://freeink.huythedev.com/features.html?lang=en) | [Tính năng](https://freeink.huythedev.com/features.html?lang=vi) |
| How to use it, all shortcuts | [User guide](https://freeink.huythedev.com/guide.html?lang=en) | [Hướng dẫn sử dụng](https://freeink.huythedev.com/guide.html?lang=vi) |
| How to update, also from an old version | [Update](https://freeink.huythedev.com/upgrade.html?lang=en) | [Cập nhật](https://freeink.huythedev.com/upgrade.html?lang=vi) |
| What is new | [Changelog](https://freeink.huythedev.com/changelog.html?lang=en) | [Lịch sử phiên bản](https://freeink.huythedev.com/changelog.html?lang=vi) |
| How fast it is, version by version | [Performance](https://freeink.huythedev.com/performance.html?lang=en) | [Hiệu năng](https://freeink.huythedev.com/performance.html?lang=vi) |

The downloads are [not signed yet](docs/CODE-SIGNING.md), so Windows or macOS may warn you at the first start. All files are also on [GitHub Releases](https://github.com/freeink-app/freeink/releases/latest). Something is wrong? [Report it](https://freeink.huythedev.com/report.html), without an account.

## Build from source

With [Rust](https://rustup.rs/) installed:

```sh
cd freeink-rs
cargo run --release -p freeink-app
```

| For contributors | |
| --- | --- |
| [Developer guide](docs/DEVELOPING.md) | Where things are, how to test, how notes are stored |
| [Performance checks](docs/PERFORMANCE-AUDIT.md) | How versions are measured, and what must stay fast |
| [Publishing](docs/GITHUB-RELEASES.md) | From a version number to the website |

[MIT license](LICENSE). Word files are laid out with [BetterOffice](https://crates.io/crates/betteroffice-docx-edit) (Apache-2.0).
