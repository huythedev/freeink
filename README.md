# FreeInk — free, offline-first handwriting for Windows and macOS

[**Bilingual user manual / Hướng dẫn sử dụng**](MANUAL.md) · [**Code signing & SmartScreen**](CODE-SIGNING.md) · [**GitHub repository**](https://github.com/huythedev/freeink) · [**Latest releases**](https://github.com/huythedev/freeink/releases)

FreeInk is an independent Scrble Ink–inspired notebook editor. It is not affiliated with Scrble or Microsoft. It is MIT-licensed and does not require accounts or subscriptions.

**Current version: `v1.1.1`** — a native app written in Rust (`freeink-rs`), for Windows 10/11 and Macs with Apple silicon.

- **New here?** Download `FreeInk-1.1.1-rust-windows-x64.exe` (Windows, nothing to install) or the `.pkg` (Mac) from the [latest release](https://github.com/huythedev/freeink/releases/latest).
- **You have the old Electron app on Windows?** Click **Updates** in it. The new app opens with all your notes. MSI installations: install the new `.msi`.
- **Updates:** the app looks for new versions by itself and installs them when you close it or click *Restart to update*.

What it does:

- Pen, pencil and highlighter with pressure, tilt and smoothing. Ink stays sharp at every zoom.
- Object and pixel eraser, lasso, shapes, ruler, text, and pictures you can move and resize.
- Opens PDFs to write on, and exports them **without quality loss**: the original pages keep their text and vectors.
- Opens Word files as text, exports PNG and JPG, and **prints**.
- Light and dark theme, English and Vietnamese, everything works from the keyboard.
- Notes save themselves on your device. `.freeink` files stay editable and move between computers.

[How to use it](MANUAL.md). Build it: `cd freeink-rs && cargo run --release -p freeink-app`. Test it: `cargo test --workspace`. Publish it: [GITHUB-RELEASES.md](GITHUB-RELEASES.md).

---

# The old Electron and browser app (up to v1.0.1)

It gets no new features. Its last version only moves people to the native app (`bridge.js`). Everything below is about this old app.

## Vietnamese interface and in-app guide

Choose **EN / VI** in the toolbar to switch English/Vietnamese interface translations. Your choice persists locally and never rewrites the text in your notebooks. Click **Guide / Hướng dẫn** to read the bilingual in-app manual.

## macOS (Intel and Apple Silicon)

Do **not** use macOS test build artifacts as public downloads. On macOS, `npm ci && bash scripts/make-macos-icon.sh && npm run dist:mac` builds locally; signing requires a Developer ID certificate. Existing Windows installers remain unchanged.

## SmartScreen / Gatekeeper

Unsigned GitHub installers may show Microsoft's SmartScreen **Unrecognized app** warning. Signing with an OV/EV certificate or Microsoft Artifact Signing helps identify the publisher and build reputation, but does **not guarantee the warning instantly disappears**. Microsoft Store is the most reliable route to avoid download warnings. On Mac, Developer ID signing + notarization is necessary for frictionless distribution. See **[CODE-SIGNING.md](CODE-SIGNING.md)**.

## Run on Windows

**No install:** Double-click `OPEN-WITHOUT-INSTALL.bat` or open `FreeInk-Standalone.html` in Microsoft Edge/Chrome. The standalone version supports writing, pasting images/text, drawing shapes, local saving, editable backups and **vector PDF export**. The standalone HTML has **no self-update, PDF import or DOCX import** because those require installed dependencies.

**Development desktop:** Install [Node.js LTS](https://nodejs.org/), then run `START-WINDOWS.bat` (or run `npm install` followed by `npm start`). It may download packages on the first run. `npm run dev` starts a local browser preview on `http://127.0.0.1:17873`.

**Installable desktop:** On Windows, run `npm run dist:win` after `npm install` to build both the normal NSIS `.exe` installer and a native Windows Installer `.msi` package in `dist/`. Both install the same app; **choose only one installer format** for a machine. The **EXE** supports in-app GitHub updates; the **native MSI** is upgraded by installing a newer MSI (e.g. through IT deployment). MSI users can use the app’s **MSI updates** button to see update instructions, but cannot self-update through the NSIS feed. A separate `npm run dist:portable` creates a portable build that DOES NOT support reliable in-place automatic updates.

## Responsiveness, pixel eraser and Windows document opening (next release)

Choose **Object eraser** or **Pixel eraser** from the shared Eraser menu. **E** activates the remembered mode; **Shift+E** selects Pixel eraser directly. Open the custom ink swatch to drag the color field and hue slider, or enter a hex color. Tool buttons use icons with tooltips. Partial erasures work on ink, shapes, text and images and survive undo, editable backups, PNG and vector PDF export. Installed EXE/MSI versions register **.freeink** files with Windows; double-clicking imports an editable copy into the running app. Edits auto-save inside FreeInk; export again to update the backup file.

Long notebooks now render nearby pages only. Undo shares unchanged stroke data, autosave writes changed notebooks, and heavy file conversions run in cancellable workers. See **[PERFORMANCE-AUDIT.md](PERFORMANCE-AUDIT.md)** for findings, migration details, measurements and Windows verification steps.

## Main features

- Pen and pencil with **24 ms trailing-ink stabilization** (toggle in Note options), full coalesced pointer input, stylus **pressure and tilt** when hardware/driver supports them, highlighter, whole-object and pixel erasers, and lasso for moving and duplicating strokes. New strokes are variable-width vectors in both the editor and exported PDF; older notes remain readable.
- Line, rectangle, ellipse, triangle and arrow shapes; typed editable text blocks.
- Clipboard paste (`Ctrl+V`) of PNG/JPEG/etc. screenshots and normal text while focused on the editor; drag and drop images onto pages; import image files.
- Paste/import images directly into the visible area, already selected for editing. Use **Hand (V)** to drag an image, or drag empty space to pan. Resize from any of eight edge/corner handles, change width and height independently, or hold **Shift** to keep proportions. Exact dimensions, duplication, deletion, layering and original proportions are available in image controls. **Space** or the middle mouse button always pans, including over images. Arrow keys nudge a selected image; Shift moves it 10 units. Selection clicks preserve undo/redo.
- Ruled, plain, grid, dots, music and dark paper; many pages per note and searchable local gallery.
- **Resolution-independent PDF export:** ink paths, shapes, lines and paper patterns use PDF vector drawing commands, not flattened JPEG page screenshots. Standard Latin text is native PDF text. Images/photographs and imported scanned PDF page backgrounds remain raster assets, so their sharpness is limited by original resolution. For text characters outside the builtin PDF WinAnsi encoding, see limitation below.
- PDF import to annotate as editable ink overlay (**desktop/npm preview**, maximum 50 PDF pages). PDF backgrounds are currently rendered at approximately 2× fitted page scale and embedded as images, not as source PDF vectors.
- DOCX import into editable FreeInk pages via locally installed Mammoth browser bundle (**desktop/npm preview**). Paragraphs, headings, simple tables and embedded inline images import in approximate reading order. This is a *reflowed document import*, not pixel-perfect Word page layout; sophisticated formatting, headers, tracked changes and equations are not preserved. Old binary `.doc` is not supported.
- Undo/redo, local IndexedDB persistence, PNG export, `.freeink` JSON backup/import.
- An **Updates** button on the desktop top bar. Installed GitHub-release NSIS apps check GitHub Releases for new versions, let the user download, and then explicitly restart into the newly installed version.

## GitHub update system

See **[GITHUB-RELEASES.md](GITHUB-RELEASES.md)** for complete setup steps and safeguards.

- **Updater location:** `updater.js` runs in the Electron main process and is kept distinct from the notebook UI. `preload.js` provides allowlisted updater actions through an IPC bridge: `status`, `check`, `download`, `install`. The browser version never receives updater privileges.
- **Update mechanism:** `electron-updater` reads the installed app's embedded GitHub provider configuration, compares version info in GitHub Releases `latest.yml`, downloads the corresponding NSIS update (integrity verified using manifest hashes) and calls `quitAndInstall` after the user confirms. No hot-swap of random source files or `eval` of fetched code.
- **App structure changes:** new releases replace the packaged application as a whole. Main-process, renderer, asset, package and folder changes are all included in the next installer, so update logic does not depend on per-file patches. Keep the Windows `appId`, release origin/owner, and app data profile stable. Schema/data format changes still require explicit versioned migrations.
- **Data safety:** FreeInk saves notes via IndexedDB. The HTTP origin remains `127.0.0.1:17873` so existing Electron notes retain their storage origin across versions. The renderer flushes unsaved notes before invoking install. Export `.freeink` backups before major migration/release changes.

## Build and test

```
npm install
npm test
npm start
npm run dist:win
```

`npm test` checks rendering, input, storage, workers and native lifecycle behavior, including real Skia pixel-erasing regressions. Run `npm run build:standalone` after editor source changes to refresh the bundled HTML. Type checks can be run via `node --check app.js` etc. The updater still needs end-to-end testing between two published versions on Windows. The release workflow builds both formats on a Windows GitHub runner and refuses to publish if either package or the updater manifest is missing.

## Limitations and privacy

- PDF drawing is fully vector for new ink and shapes. Photographs, raster annotations, and imported PDF page backgrounds are not magically made vector. Standard built-in PDF fonts do not contain every Unicode glyph; non-WinAnsi text (including some Vietnamese characters and emoji) can be substituted in PDF export. The in-app canvas and editable `.freeink` preserve the original Unicode text. Full embedded Unicode font support remains a planned improvement.
- PDF and DOCX imports require the `npm install` dependencies; these are bundled into installed builds, but the single-file standalone HTML cannot include them without significantly increasing size.
- Automatic updates only work for installed NSIS EXE versions built with valid GitHub publishing metadata. Development, browser, and portable modes do not self-update. GitHub owner/repo and release access must be configured when producing release installers. The unsigned Windows installer may trigger Microsoft SmartScreen; obtain code signing before widespread distribution.
- Not a complete commercial-feature clone: no handwriting OCR, polished palm rejection, precise ruler tools, collaboration, sync, layout-faithful DOCX importer or lossless vector-preserving import of existing PDFs yet.
- Notes are private and stored on this device. No analytics, tracking, remote sync or telemetry. External access is only used for app update checks in the packaged installed desktop version, as expected by the feature.

Source code: MIT License. `index.html`, `style.css`, `app.js`, `vector-pdf.js` form the editor; `electron.js`, `preload.js`, `updater.js`, `server.js` form the desktop shell, native bridge, updater and localhost static server.

## macOS Universal builds (Intel + Apple Silicon)

Unsigned test apps may need explicit Gatekeeper approval to open, and in-app Mac auto-updates remain disabled. See [CODE-SIGNING.md](CODE-SIGNING.md) for free Windows signing paths (Store MSIX, eligible SignPath Foundation OSS) and Apple's paid Developer ID option.
