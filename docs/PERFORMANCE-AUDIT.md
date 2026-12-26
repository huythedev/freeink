# Performance and reliability checks

This document covers the native FreeInk app. The [Electron audit](https://github.com/freeink-app/freeink/blob/v1.1.1/PERFORMANCE-AUDIT.md) records earlier canvas, worker and IndexedDB changes. Its V8 benchmark numbers apply only to that implementation.

## Measurements

The [Performance page](https://freeink.huythedev.com/performance.html) compares released versions from 0.2.0 on. Its numbers live in one file, [`performance.json` on `gh-pages`](https://github.com/freeink-app/freeink/blob/gh-pages/performance.json), with every single result. Do not copy them into other documents.

To measure a release, on a Mac with Apple silicon, Rust, Node 22 and the GitHub CLI:

```sh
node bench/run.mjs <work folder> <checkout of gh-pages>/performance.json 1.17.0
```

It takes the versions from their tags and leaves this checkout and your own notes alone. One version needs about 5 minutes and 3 GB in the work folder. Compare only results from the same computer. The first version takes longer, because it also gets 1.0.1, whose PDF reader checks the exported text.

| File | What it does |
| --- | --- |
| [run.mjs](../bench/run.mjs) | Runs three rounds, every second one backwards, and writes the results. Measures the start, memory and idle processor of the released app, without a network so that it cannot update itself. |
| [workload.mjs](../bench/workload.mjs) | The handwriting, the worksheet and the two PDFs that every version gets. |
| [prepare.mjs](../bench/prepare.mjs) | Builds a version from its tag, together with the two files below. |
| [native.rs](../bench/native.rs) | Works in a native version with input events, frame by frame and without a window. `@since` marks what older versions do not have. |
| [live.rs](../bench/live.rs) | Scrolls and writes in the real window and counts its frames. |
| [web.mjs](../bench/web.mjs) | Does the same in the Electron versions, with real mouse, wheel and key events. |

When a change breaks `native.rs`, put the new way behind `@since` and keep the old versions working. How the times of the two kinds compare, and what they leave out, is under [How it was measured](https://freeink.huythedev.com/performance.html#method).

## Native behavior to preserve

| Area | Implementation | Regression to watch for |
| --- | --- | --- |
| [Long notebooks](../freeink-rs/crates/freeink-app/src/canvas.rs) | Keep the current page and nearby views. At effective scale up to 2×, allow an extra page on each side. At higher scales, drop that margin. | Texture memory growing with every page visited |
| [Partly erased things](../freeink-rs/crates/freeink-render/src/draw.rs) | Draw them on a layer of their own size, then put that on the page. | A layer as large as the page for each of them |
| [Eraser marks](../freeink-rs/crates/freeink-render/src/eraser.rs) | Draw each mark once and use its picture for every line that it went over. | Drawing the mark again for each line |
| [Pages full of ink](../freeink-rs/crates/freeink-render/src/bands.rs) | Cut the rows with ink into bands for all processor cores, and draw all strokes in a row at once. Pencil, highlighter and erased ink get a layer of their own size before. The cores take the next piece when they are done, because some are three times as fast as others. | One core for the whole page, or equal shares, which wait for the slowest core |
| [Pages out of view](../freeink-rs/crates/freeink-app/src/canvas.rs) | One spare page per frame, for 4 ms, and none in a frame that had to draw a page in view. | Opening a note draws its second page, too, before the first one shows |
| [Notes in memory](../freeink-rs/crates/freeink-io/src/storage.rs) | A page is read while the next one comes from the disk, and its text is dropped at once. A point of ink takes 40 bytes and its list no spare room. | The text of a whole notebook in memory, or a larger `RawSample`: a full notebook of 200 pages has two million |
| [Large files](../freeink-rs/crates/freeink-io/src/) | Ink for a PDF, and the pages of a `.freeink` file, are written and checked on all cores. | A long export on one core |
| [Frames](../freeink-rs/crates/freeink-app/src/main.rs) | Only one frame waits for the screen. On a Mac this keeps 60 frames per second, and shows ink up to 16 ms sooner than two. | A longer queue, or a frame that takes longer than the screen needs |
| [Zoom](../freeink-rs/crates/freeink-app/src/state/pages.rs) | Reuse a valid page texture during zoom. After 150 ms, redraw at the new display scale within the GPU texture limit. | Rebuilding every page for every wheel event, or leaving text blurry after zoom settles |
| [Ink and undo](../freeink-rs/crates/freeink-app/src/state/notes.rs) | Share unchanged items between history snapshots. Render the live gesture separately from finished content. | Strokes shifting on pen lift, or undo history copying every point on the page |
| [Local saves](../freeink-rs/crates/freeink-io/src/storage.rs) | Store changed pages in SQLite, one row for each. Pages behind a new or deleted one only get a new number. The text of changed pages is made on all cores, 16 pages at a time. Schedule a save about a second after editing pauses, defer it during a stroke and retry failed saves. | Lost edits on note changes, false success messages, writes during a stroke, or the text of a whole notebook in memory |
| [PDF](../freeink-rs/crates/freeink-io/src/pdf_import.rs) | Retain source pages for export and store PDF data separately from note JSON. | A rotated page exporting with misplaced ink, duplicate source data or flattened text |
| [Printing](../freeink-rs/crates/freeink-app/src/print.rs) | A worker sends the pages, and another one asks the printers. A disconnected worker clears the active job. A Word file is laid out for the printer in a worker, too. | An interrupted Windows job permanently disabling Print |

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

Attach repeatable steps and anonymized test files to a [bug report](https://github.com/freeink-app/freeink/issues). Record actual measurements separately from expected behavior.
