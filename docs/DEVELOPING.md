# FreeInk developer guide

The Rust port became the main desktop app in **1.1.0**. The original port plan is [archived at the 1.1.1 tag](https://github.com/freeink-app/freeink/blob/v1.1.1/docs/RUST-PORT-PLAN.md). This guide describes the shipping workspace.

## Build and test

Install [Rust stable](https://rustup.rs/). On Linux, see [Rust CI](../.github/workflows/rust-ci.yml) for the system packages used by the Ubuntu runner.

```sh
cd freeink-rs
cargo fmt --all -- --check
cargo test --workspace
cargo run --release -p freeink-app
```

CI checks Windows, macOS and Linux. Public native downloads target Windows x64 and Apple silicon. Use the [release workflow](GITHUB-RELEASES.md) to make distribution packages.

## Where things are

| Folder | What belongs there |
| --- | --- |
| [freeink-rs](../freeink-rs/) | The app: its code in `crates/`, the Windows installer, test scripts and the reference data in `fixtures/` |
| [legacy-electron](../legacy-electron/) | Moves the notes of the old Electron app to this one, so that its users can update |
| [bench](../bench/) | [Measures released versions](PERFORMANCE-AUDIT.md#measurements) for the Performance page of the website |
| [report-server](../report-server/) | Mails the [reports](#reports) from the app and the website to the maintainer |
| [docs](.) | Everything written for contributors. The [user guide](https://freeink.huythedev.com/guide.html) is on the website only, whose source is the branch [gh-pages](https://github.com/freeink-app/freeink/tree/gh-pages) |
| [assets](../assets/) | The logo. `app.icns` is `app.svg` with Mac corners (`rx="9"`) on 824 of 1024 dots; with other corners macOS puts it on a grey plate. `avatar.png`, made from `avatar.svg`, fills its whole square, for profiles on other sites |

## Where changes belong

| Crate | Responsibility |
| --- | --- |
| [freeink-app](../freeink-rs/crates/freeink-app/src/) | The program: windows, tools, saving, printing, file associations and updates |
| [freeink-input](../freeink-rs/crates/freeink-input/src/) | Pointer events, pen history, pressure and palm handling |
| [freeink-ink](../freeink-rs/crates/freeink-ink/src/) | The shape of a stroke: `smooth.rs` steadies the points, `ribbon.rs` gives them width and ends |
| [freeink-core](../freeink-rs/crates/freeink-core/src/) | Notes, history, selection geometry, stroke splitting, validation and EN/VI strings |
| [freeink-render](../freeink-rs/crates/freeink-render/src/) | `draw.rs` draws a page, `surface.rs` shows it with the stroke in progress and draws only the items that changed since the last time, `bands.rs` draws many strokes on all processor cores, `eraser.rs` takes away what was erased, plus text, PDF pages and image export |
| [freeink-io](../freeink-rs/crates/freeink-io/src/) | SQLite, editable files, image import, Word import for files that `freeink-word` cannot edit, PDF import and vector export |
| [freeink-word](../freeink-rs/crates/freeink-word/src/) | A Word file that is edited in place: `session.rs` opens and saves it, `story/rewrite.rs` puts changed text back into its XML, `typing.rs` and `caret.rs` edit, `ink.rs`, `object.rs` and `drawing.rs` are its ink, `view.rs` lays out the pages, `painter.rs` draws them on a thread of its own, and `print.rs` turns the file into pages for the printer |

Inside `freeink-app/src`:

| Place | Job |
| --- | --- |
| `main.rs` | Start, keyboard shortcuts and the order in which a frame is drawn |
| `state.rs`, `state/` | What the app knows and does. One file per job: `notes`, `pages`, `items` on a page, `selection` to move and resize them, `clipboard`, `files`, `export`, `backup`, `settings`, `update`, `report` to the developer, `old_notes` of the Electron app, `first_notes` in the Microsoft Store, `word` for the Word file of a note |
| `ui.rs`, `ui/` | Shared looks, then one file per bar and for the windows. `help.rs` is the help window, with the links to the website. `tour.rs` is the feature tour: a part of the window calls `mark` with its name, and a step lights it up. `motion.rs` has all movement: use it instead of a clock of your own, so that it stops where the computer shows no animations |
| `canvas.rs`, `canvas/` | The page area. `gesture.rs` is what the pen does to it, `selection.rs` the frame around what is selected, `text_box.rs` the box for typing, `marking.rs` the highlighter that follows the text, `word_text.rs` the caret in a Word file |
| `window_windows.rs` | The size and the taskbar icon of the window on Windows, before it is shown |
| `print.rs`, `print_windows.rs`, `print_mac.rs` | Printing: the pages and the job, and the printers of each system. The print window is `ui/print.rs` |
| `cloud.rs`, `state/cloud.rs`, `ui/cloud.rs` | [FreeInk Cloud](#freeink-cloud): the thread that talks to the server, what the app does with its answers, and the window |
| `updater.rs`, `updater/` | Finding a new version; `download.rs` gets its file and refuses one without the checksum of the release, `install.rs` puts it in place, and `rollback.rs` brings the old one back when it cannot start. An app for all users of a Windows PC gets the installer instead, which asks for an administrator, and has no way back |
| `file_type.rs`, `instance.rs` | `.freeink` files and the icon in Explorer, and one running app at a time |

## Keep it tidy

The general rules are in [AGENTS.md](../AGENTS.md). For this repository they mean:

- A file does one job. Around 600 lines, look for a second job to move out. Do not split a file that has only one: many tiny files are as hard to follow as one huge file.
- Tests sit at the end of the file they test. Tests that draw with made-up pen events are in `canvas/tests.rs`. `canvas/monkey.rs` uses the app at random and checks that nothing is lost: after a larger change, run it longer with `FREEINK_MONKEY=1-50 cargo test --release -p freeink-app random_use`.
- Delete code, files and options when nothing uses them. Git keeps the old version.
- Files that programs create, such as `dist/` and `target/`, stay out of Git.

## Keep notebooks readable

- [NotebookStore](../freeink-rs/crates/freeink-io/src/storage.rs) stores the library in `freeink.db` under the platform’s local app data directory, or [elsewhere in the Microsoft Store](#in-the-microsoft-store). Every page is a row of its own, so a save writes only the pages that changed. Up to 1.2 the pages were inside the note; such notes still open, and their next save moves the pages out. FreeInk 1.2 cannot show notes saved by 1.3, but keeps them. Keep unreadable rows intact. Only an item whose numbers were saved as `null` is left out when its page is read. A database error must remain visible to the user.
- Text in an open text box is not on the page yet, but every save writes the note as if the box were closed. The box keeps the id of its item, so the text is there once. Undo takes one box as one step.
- Only the open note has its pages in memory. For any other one, `Note::closed` holds what the list shows, and `complete_note` reads the pages. A damaged page therefore shows when its note is opened or backed up; the app then leaves the mark `check-library.tmp` in `backups`, and the next start checks the library and repairs it from a copy.
- The library remembers which note is about to be shown (`opening_note_id`) until its first frame is done. If the app crashes there, the next start opens another note. A crash that ends the app is written to `crash.log` beside the library; one that is caught, as with a damaged PDF, is not.
- A new version must not change the library before its first window is shown. Until then `rollback.rs` can put the version before it back, which has to read the same library.
- [backup.rs](../freeink-rs/crates/freeink-io/src/backup.rs) copies `freeink.db` once a day into `backups` beside it, and into the folder named in `backups/second-folder.txt`. A library that SQLite calls damaged is renamed to `damaged-<time>.db`, and the newest copy that passes a full check takes its place. A library that is gone or empty is replaced, too, and this is decided before SQLite opens it, because that would begin a new one. If a library is lost and no copy is good, the user is told once. The new library then forgets the second folder and says where it was, so that its copies cannot push out old ones on a drive that was away. The copy waits as `restore-<time>-<day>`, so a start after a power cut finishes the job. Other errors, such as a full disk, never replace the library. If the file is only in use at the start, FreeInk tries again for 3 seconds.
- [File handling](../freeink-rs/crates/freeink-app/src/state/files.rs) distinguishes the local library from a linked `.freeink` or `.docx` file. Test both save paths, reloads and undo when changing either one. Another PC may write to a linked file, for example through a cloud folder. So the library remembers a hash of each linked file as FreeInk last read or wrote it, under `linked_versions` in `meta`. When the file has another one, `Ctrl + S` first keeps its version as a note, or loads it if nothing changed here.
- Imported PDFs keep the source document. The renderer uses hayro for display. [PDF export](../freeink-rs/crates/freeink-io/src/pdf_import.rs) uses lopdf to combine the original pages with the annotations. Check both rotated and upright pages.
- Room on a PDF page is `PdfPage::parts`: which rows of the original are shown where. [room.rs](../freeink-rs/crates/freeink-core/src/room.rs) in `freeink-core` lays the parts out, `pdf_rows.rs` in `freeink-render` finds the rows that can be cut in the picture of the page, `state/room.rs` in `freeink-app` has the caret and moves the ink, and `pdf_parts.rs` in `freeink-io` exports the page by drawing the original once for each part, clipped. To check it on real files, run `FREEINK_PDFS=<folder> cargo test --release -p freeink-app room_in_the_pdfs -- --nocapture`: it compares every export with the screen
- The highlighter finds words in three places: `pdf_text.rs` in `freeink-render` reads the letters of a PDF page, typed texts have them from their layout, and [words.rs](../freeink-rs/crates/freeink-core/src/words.rs) in `freeink-core` makes words and lines of both and tells which are between two places. What it leaves is ordinary highlighter ink, one straight stroke for each line, so older versions show it. In a Word file it sets the highlight of the text
- A Word file is a note with `Note::word`: the whole `.docx`, stored in the table of the PDFs (`pdfs`) under an id that is new after every change. Its pages in the library are blank and only tell how many there are. While it is open, `FreeInkApp::word` holds the document, and `current_note` returns a stand-in with the same id whose pages list the ink, so that the tools work as usual. `library_note` is the note itself, with the title. `keep_word` puts the document into it before every save. What a tool changes there goes into the document at once, or 0.6 s after the last line that was drawn, because a new layout takes long in a long file. The history is the one of the document.
- A Word file is printed like an imported PDF: the engine writes its text and pictures as a PDF, and the ink lies on it as items. It is opened a second time for that, on another thread, as it was just saved. If a font must not be put into a PDF, all pages become pictures.
- Printing on the Mac goes through CUPS: `print_mac.rs` places the pages on sheets of the chosen paper with Core Graphics, so they stay sharp. On Windows each page is drawn as a picture for the driver. To see the sheets without a printer, run `FREEINK_KEEP_PRINT=<file.pdf> cargo test -p freeink-app print` and open the file.
- Ink in a Word file is an object in a paragraph (`w14:contentPart` with an InkML part), as Word writes it. The layout engine, [BetterOffice](https://crates.io/crates/betteroffice-docx-edit), only sees a thin picture in its place that tells where the paragraph is. Saving changes only the XML of the paragraphs that were edited, and reads the result again before it is written: if the text differs, the file is not touched.
- Add labels to [i18n.rs](../freeink-rs/crates/freeink-core/src/i18n.rs) and check both languages at the minimum window size.
- Write texts for people who know little about computers: say what happens, with everyday words. No “sync”, “clipboard”, “DOCX” or “vector”.

## In the Microsoft Store

The package holds the same EXE as the GitHub release. `freeink_io::from_store` asks Windows whether the program runs in a package. There is no build of its own, so nothing goes to the Store that was not used before. [How to publish it](GITHUB-RELEASES.md#microsoft-store).

| What | Installed from GitHub | From the Store |
| --- | --- | --- |
| Library | `%LOCALAPPDATA%\freeink\FreeInk\data` | `%USERPROFILE%\FreeInk Notes`. In AppData, Windows would put new files into a private folder and delete them with the app, but open old ones where they are, which tears SQLite’s files apart. [store.rs](../freeink-rs/crates/freeink-io/src/store.rs) |
| First start | Takes over notes of the Electron app if its last version left them | Copies the library of an installed FreeInk, once. That library is only read. If it is open, the user is asked to close it |
| Updates | Downloads them from GitHub and replaces itself | [updater/store.rs](../freeink-rs/crates/freeink-app/src/updater/store.rs) asks the Store as often. If there is a new version, the button in the top bar appears and opens the page of FreeInk in the Store. The app never asks GitHub, which has new versions days before |
| `.freeink` files | Entries in the registry at every start | The manifest. The app writes nothing to the registry |

Everything else is the same. Known limits:

- After the first start, both apps have their own notes. To bring notes over later, in either direction, use **Save → Back up all notes…** and open that file in the other app.
- The folder for a second copy of the backups is not taken over. Choose it again.
- The Store app does not know the Electron app. Update the old app first with its own button, then install the one from the Store.
- Windows 10 1903 or newer, x64. Older ones would give the package a copy of the lock of the installed app, and the notes could change while they are copied.
- Do not add the capability `unvirtualizedResources` to use one library for both: Microsoft gives it to few kinds of apps.

[msix.ps1](../freeink-rs/installer/msix.ps1) makes the package from [AppxManifest.xml](../freeink-rs/installer/AppxManifest.xml) with the Windows SDK. To try it on a disposable Windows, run it with `-TestCertificate` as an administrator and open the package with `Add-AppxPackage`.

## FreeInk Cloud

**••• → FreeInk Cloud…** keeps the notes the same on several computers, through a [server](https://github.com/freeink-app/freeink-cloud) that everybody can run. It is off until somebody signs in. Until then nothing starts, nothing is sent and the library is not changed.

The crates `freeink-sync` (encryption, merging) and `freeink-library` (what changed in `freeink.db`) come from the repository of the server, where [the design](https://github.com/freeink-app/freeink-cloud/blob/main/docs/DESIGN.md) is explained and most of the tests are. Here is only what belongs to the app:

- Signing in adds tables and triggers to `freeink.db` that note what changed, so no place that saves has to know of the cloud. Signing out removes them. An older FreeInk opens such a library as before, and its changes are noted, too.
- The account and its key are in `cloud/account.json` beside the library, because copies of the library go to other places.
- A thread does all of the work with a connection of its own. Before it writes into a note, it asks the window with `Question`. The window saves first, and says no while somebody is drawing or typing there. Then it takes over what was written: the view, the selection and undo stay.
- Changes are sent 30 seconds after the last one, or after 2 minutes of steady writing. A Word file waits until it is closed or for an hour, because it is sent as a whole.
- Nothing waits for the server, except the end of the app: at most 10 seconds for the last changes.

The tests with two computers need the server. Without it they do nothing. `rust-ci.yml` installs the one of the commit in `Cargo.toml`, on Linux and Windows. That commit must be on `main` of freeink-cloud.

```sh
cargo build --manifest-path <freeink-cloud>/Cargo.toml
FREEINK_CLOUD=<freeink-cloud>/target/debug/freeink-cloud cargo test -p freeink-app -- cloud two_computers
```

After a larger change, also run `random_use_on_two_computers` with more seeds, as [above](#keep-it-tidy).

## Reports

**••• → Report a problem** in the app and the [report page](https://freeink.huythedev.com/report.html) send the same JSON to `freeink.huythedev.com/api/report`, a Cloudflare Worker. It checks the report, mails it and keeps nothing. `crash.log` goes along only if the user ticks it. Test the Worker with `node --test report-server/worker.test.mjs`.

To set it up once:

1. In the Cloudflare dashboard, open **Email Service → Email Sending** and onboard `huythedev.com`. Do not onboard **Email Routing**: it would take the mail of the domain away from its present provider.
2. Under **Destination addresses**, add the address that gets the reports and open the link in the mail from Cloudflare. It can take a few minutes until mail to it is allowed.
3. In `report-server/`, run `npx wrangler login`, `npx wrangler deploy` and `npx wrangler secret put REPORT_TO`, and type that address. It is a secret so that it is not in this repository.

After a change, `npx wrangler deploy` is enough. Released apps keep sending to this address, those up to 1.16.1 to `huythedev.com/freeink/api/report`, so keep both working, and do not remove or rename a field. `npx wrangler tail` shows why a mail was not sent.

## Electron compatibility

[legacy-electron](../legacy-electron/README.md) moves the notes of the old app to the native one. It has no editor. If moving fails, people can try again or install 1.0.1. Preserve the old profile, origin, installer IDs and original notes.

For changes to that path, run these checks with Node.js 22.

```sh
cd legacy-electron
npm ci
npm test
```

Releases normally reuse the installers that were built from this folder before. See the **bridge** option in the [release checklist](GITHUB-RELEASES.md#test-and-publish). When nobody updates from the old app any more, delete the folder, its workflow, `state/old_notes.rs` and the bridge steps of the release.

The [golden fixtures](../freeink-rs/fixtures/) capture how the old JavaScript editor drew and erased. They were recorded at the [1.2.0 tag](https://github.com/freeink-app/freeink/tree/v1.2.0/legacy-electron/scripts). Do not change them to make a test pass.

[Performance checks](PERFORMANCE-AUDIT.md) · [Website](https://github.com/freeink-app/freeink/tree/gh-pages)
