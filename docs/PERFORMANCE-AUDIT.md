# Performance and reliability checks

This document covers the native FreeInk 1.5.0 release. The [Electron audit](https://github.com/huythedev/freeink/blob/v1.1.1/PERFORMANCE-AUDIT.md) records earlier canvas, worker and IndexedDB changes. Its V8 benchmark numbers apply only to that implementation.

## Compared with the Electron app

Measured on 23 December 2026 on an Apple M5 with 24 GB and macOS, with release builds. Both apps opened the same note: 50 pages with 250 strokes each, 500,000 pen samples. Values are the middle of three runs.

| | Electron 1.0.1 editor | Native 1.3.0 |
| --- | ---: | ---: |
| Windows download | 91.9 MB | 10.6 MB |
| Memory with the note open | 509 MB in 4 processes | 154 MB in 1 process |
| Start until the note is ready | 673 ms | 475 ms |
| Processor while idle | 0.0 % | 0.4 % |
| PDF export | 4.3 s, 99.6 MB | 1.6 s, 40.8 MB |

Memory is the sum of `footprint` over all processes of the app. The delay between pen and ink, and all of this on Windows, are not measured yet.

A save after one stroke, with 400 strokes on each page:

| Pages | Native 1.2 | Native 1.3.0 |
| ---: | ---: | ---: |
| 20 | 48 ms | 12 ms |
| 100 | 255 ms | 15 ms |

A library with 50 notes of 20 pages, 250 strokes on each:

| | Native 1.4.0 | Native 1.5.0 |
| --- | ---: | ---: |
| Start until the window shows | 1.7 s | 0.3 s |
| Memory | 500 MB | 131 MB |
| Size of the library | 538 MB | 221 MB |

A note with 1,000 pages and 120 strokes on each opens in 0.2 s and takes 331 MB of memory. A save after one stroke takes 5 ms.

Redrawing a page with 30 partly erased shapes and texts at 200% takes 19 ms, before 1.5.0 394 ms.

Lifting the pixel eraser on a page with 400 dense strokes at 150% takes 91 ms, before 1.12.0 665 ms.

## Native behavior to preserve

| Area | Implementation | Regression to watch for |
| --- | --- | --- |
| [Long notebooks](../freeink-rs/crates/freeink-app/src/canvas.rs) | Keep the current page and nearby views. At effective scale up to 2×, allow an extra page on each side. At higher scales, drop that margin. | Texture memory growing with every page visited |
| [Partly erased things](../freeink-rs/crates/freeink-render/src/draw.rs) | Draw them on a layer of their own size, then put that on the page. | A layer as large as the page for each of them |
| [Eraser marks](../freeink-rs/crates/freeink-render/src/eraser.rs) | Draw each mark once and use its picture for every line that it went over. | Drawing the mark again for each line |
| [Frames](../freeink-rs/crates/freeink-app/src/main.rs) | Only one frame waits for the screen. On a Mac this keeps 60 frames per second, and shows ink up to 16 ms sooner than two. | A longer queue, or a frame that takes longer than the screen needs |
| [Zoom](../freeink-rs/crates/freeink-app/src/state/pages.rs) | Reuse a valid page texture during zoom. After 150 ms, redraw at the new display scale within the GPU texture limit. | Rebuilding every page for every wheel event, or leaving text blurry after zoom settles |
| [Ink and undo](../freeink-rs/crates/freeink-app/src/state/notes.rs) | Share unchanged items between history snapshots. Render the live gesture separately from finished content. | Strokes shifting on pen lift, or undo history copying every point on the page |
| [Local saves](../freeink-rs/crates/freeink-io/src/storage.rs) | Store changed pages in SQLite, one row for each. Schedule a save about a second after editing pauses, defer it during a stroke and retry failed saves. | Lost edits on note changes, false success messages or writes during a stroke |
| [PDF](../freeink-rs/crates/freeink-io/src/pdf_import.rs) | Retain source pages for export and store PDF data separately from note JSON. | A rotated page exporting with misplaced ink, duplicate source data or flattened text |
| [Printing](../freeink-rs/crates/freeink-app/src/print.rs) | Windows sends pages in a worker, and another one asks the printers. A disconnected worker clears the active job. macOS prints via PDFKit. | An interrupted Windows job permanently disabling Print |

## Automated checks

Run from `freeink-rs/`. The first command covers the workspace. The remaining commands isolate common regressions.

```sh
cargo test --workspace
cargo test -p freeink-app long_notes_scroll_through_every_page
cargo test -p freeink-app edits_are_saved_after_a_pause_and_undo_shares_items
cargo test -p freeink-app linked_file_changes_are_remembered_after_restart
cargo test -p freeink-app a_print_job_that_crashed_does_not_block_the_next
cargo test -p freeink-io --test io
cargo test -p freeink-render --test render_pixels
```

For migration issues, run `cargo test -p freeink-app notes_of_the_old_app_move_over_once` and review the [three Windows update tests](GITHUB-RELEASES.md#test-and-publish).

## Checks on real devices

Record the app version, OS, display scaling, pen model, page count and zoom. Use the same test notebook for both builds. Keep a backup and use a copy for destructive checks.

1. Scroll a long notebook from start to end and back. Repeat at high zoom. Record peak memory and memory after returning to the first page.
2. Draw dots, slow diagonal strokes and fast curves with a pen. Check pressure on and off. Cut a line in two, erase one piece, then undo.
3. Type into a note and switch notes immediately. Close and reopen the app. Verify the edit, then check that local autosave and an explicit save to a linked file have the expected results.
4. Mark a point on a rotated PDF page. Export, reopen and compare the ink position with the original. Print a range containing portrait and landscape pages, cancel, then start another job.

Attach repeatable steps and anonymized test files to a [bug report](https://github.com/huythedev/freeink/issues). Record actual measurements separately from expected behavior.
