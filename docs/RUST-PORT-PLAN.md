# FreeInk developer guide

The Rust port became the main desktop app in **1.1.0**. The original port plan is [archived at the 1.1.1 tag](https://github.com/huythedev/freeink/blob/v1.1.1/docs/RUST-PORT-PLAN.md). This guide describes the shipping workspace.

## Build and test

Clone the whole repository so relative references to [assets](../assets/) resolve. Install [Rust stable](https://rustup.rs/). On Linux, see [Rust CI](../.github/workflows/rust-ci.yml) for the system packages used by the Ubuntu runner.

```sh
cd freeink-rs
cargo fmt --all -- --check
cargo test --workspace
cargo run --release -p freeink-app
```

CI checks Windows, macOS and Linux. Public native downloads target Windows x64 and Apple silicon. Use the [release workflow](../GITHUB-RELEASES.md) to make distribution packages.

## Where changes belong

| Crate | Responsibility |
| --- | --- |
| [freeink-app](../freeink-rs/crates/freeink-app/src/) | egui workspace, commands, page views, autosave scheduling, printing, file associations and updates |
| [freeink-input](../freeink-rs/crates/freeink-input/src/) | Pointer events, pen history, pressure and palm handling |
| [freeink-ink](../freeink-rs/crates/freeink-ink/src/) | Stroke sampling, smoothing and geometry |
| [freeink-core](../freeink-rs/crates/freeink-core/src/) | Notes, history, selection geometry, stroke splitting, validation and EN/VI strings |
| [freeink-render](../freeink-rs/crates/freeink-render/src/) | Live and finished strokes, text shaping, PDF page rendering and image export |
| [freeink-io](../freeink-rs/crates/freeink-io/src/) | SQLite, editable files, Word and image import, PDF import and vector export |

## Keep notebooks readable

- [NotebookStore](../freeink-rs/crates/freeink-io/src/storage.rs) stores the library in `freeink.db` under the platform’s local app data directory. Keep unreadable rows intact. A database error must remain visible to the user.
- [App state](../freeink-rs/crates/freeink-app/src/state.rs) distinguishes the local library from a linked `.freeink` file. Test both save paths, reloads and undo when changing either one.
- Imported PDFs keep the source document. The renderer uses hayro for display. [PDF export](../freeink-rs/crates/freeink-io/src/pdf_import.rs) uses lopdf to combine the original pages with the annotations. Check both rotated and upright pages.
- Add labels to [i18n.rs](../freeink-rs/crates/freeink-core/src/i18n.rs) and check both languages at the minimum window size.

## Electron compatibility

The files at the repository root support old notebooks and Windows upgrades. [bridge.js](../bridge.js) copies data from the old app into a migration folder and starts the native app. [bridge-page.js](../bridge-page.js) reads the old browser storage. Preserve the old profile, origin, installer IDs and original notes.

For changes to that path, run these checks from the **repository root** with Node.js 22.

```sh
npm ci
npm test
```

The [golden fixtures](../freeink-rs/fixtures/) capture the reference JavaScript behavior. Regenerate them with `node scripts/record-rust-fixtures.cjs` only after an intentional reference change. Review the diff and rerun the Rust tests.

[Legacy editor](ELECTRON.md) · [Performance checks](../PERFORMANCE-AUDIT.md) · [Website](https://github.com/huythedev/freeink/tree/gh-pages)
