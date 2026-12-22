# FreeInk Rust Native Port — Architecture & Planner/Worker Contract

This document defines the architecture, invariants, phase roadmap, and **Planner (Gemini Neon High) ↔ Worker (Gemini Helium Medium)** workflow for porting FreeInk from Electron/Canvas2D to a native Rust desktop application (`freeink-rs/`).

> **Status (December 2026): done.** The Rust app replaced the Electron app with version 1.1.0. This plan is kept as a record; the parts below describe the start of the work. Written since and not in the plan: PDF pages are drawn with `hayro` and exported without quality loss (`lopdf`), printing (`crates/freeink-app/src/print.rs`), lines cut by the pixel eraser (`crates/freeink-core/src/split.rs`), and moving over the notes of the old app (`bridge.js`). How to use the app: [MANUAL.md](../MANUAL.md). How to publish it: [GITHUB-RELEASES.md](../GITHUB-RELEASES.md).

The existing Electron app at the repository root stays untouched as the live reference oracle and shipping app until the Rust port reaches Phase 5 parity.

---

## 1. Hybrid Porting Strategy (`rust-anything` Record → Port → Gate)

Inspired by [`erkamyaman/rust-anything`](https://github.com/erkamyaman/rust-anything):

- **Pure logic (~70% of codebase) → Record / Port / Gate:**
  - `scripts/record-rust-fixtures.cjs` executes the live JS reference modules (`ink-engine.js`, `runtime.js`, `image-tools.js`, `color-picker.js`) and writes deterministic JSONL golden fixtures into `freeink-rs/fixtures/*.jsonl`.
  - Each pure Rust crate includes a `tests/golden_gate.rs` integration test that replays every recorded input/output/error case against Rust. A module is only accepted when every gate case matches (`1e-4` float tolerance on geometry, exact equality on validation errors/bounds/hex colors).
- **OS Input, Renderer & UI (~30% of codebase) → Native Clean Architecture:**
  - Rather than mimicking DOM/Canvas2D, we replace Electron's latency ceiling with:
    - **Win32 `WM_POINTER` + `GetPointerPenInfoHistory`** (240Hz coalesced stylus samples, hardware pressure `0..1024`, tilt, eraser flag, palm rejection).
    - **Tile/Dirty-Rect Wet-Dry Renderer (`tiny-skia` behind `PageRenderer` trait)** for < 4ms frame times and crisp vector zoom (40%–400%), leaving a clean seam to plug in `vello` GPU compute later.
    - **`eframe` / `egui` (`wgpu`)** shell with partial texture uploads (`TextureHandle::set_partial`).

---

## 2. Cargo Workspace Layout

```text
freeink-rs/
├── Cargo.toml                  # Workspace manifest + pinned compatible versions
├── .gitignore
├── fixtures/                   # Recorded golden JSONL fixtures from JS reference
│   ├── ink-engine.jsonl
│   ├── runtime.jsonl
│   ├── image-tools.jsonl
│   └── color-picker.jsonl
└── crates/
    ├── freeink-ink/            # Pure Rust: 1:1 port of ink-engine.js + golden_gate
    ├── freeink-core/           # Pure Rust: .freeink v2 Serde, CoW History, runtime, image_tools, color + golden_gate
    ├── freeink-input/          # OS Input: VelocityPressureSim, StrokePredictor, PalmRejector, Win32 WM_POINTER
    ├── freeink-render/         # Headless testable: tiny-skia Wet/Dry renderer, PageRenderer trait, pixel tests
    ├── freeink-io/             # (Phase 1) SQLite WAL store, atomic .freeink link, pdf-writer, pdfium-render, DOCX
    └── freeink-app/            # Runnable Phase 0 prototype binary (eframe + egui + wgpu + HUD)
```

---

## 3. Shared Invariants (Do Not Break)

1. **Coordinate space:** Page units are `PAGE_W = 816.0`, `PAGE_H = 1056.0`, origin `(0, 0)` at top-left, `+x` right, `+y` down (matching Canvas2D and `vector-pdf.js` transform).
2. **`.freeink` v2 format parity:** Every notebook saved by Electron opens in Rust and vice versa (`{ app: "FreeInk", version: 2, note: { title, pages: [{ template, items }] } }`).
3. **Neutral pen pressure:** `width_at` at `p = 0.5`, `tx = ty = 0` for `InkTool::Pen` MUST equal `1.0 * base_width`.
4. **2-point straight stroke:** Must remain untapered so pixel-eraser edge regressions match JS pixel-for-pixel.
5. **Security bounds:** Keep all `LIMITS` (`200` pages, `20_000` items, `1_000_000` points, `250_000` text chars, `4_000_000` image pixels, `4096` max edge, `75 MiB` file limit).

---

## 4. Phase Roadmap & Go/No-Go Gates

| Phase | Scope | Crates | Exit Criteria |
|---|---|---|---|
| **Phase 0 (Current)** | Feel-first prototype + Golden Fixtures | `ink`, `core`, `input`, `render`, `app` | Golden gates pass; headless pixel tests pass; frame time `< 4 ms` while writing on 500+ strokes; RAM `< 60 MB`; crisp zoom at 300% |
| **Phase 1** | Persistence & `.freeink` v2 I/O | `freeink-io`, `app` | Open/Save/Link `.freeink` files (`rfd`), SQLite WAL autosave, library backup/restore |
| **Phase 2** | Full drawing & image editing | `core`, `render`, `app` | Object & Pixel eraser (`DestinationOut` masks + `aspect`), Lasso, 5 Shapes, Ruler, Image resize (8 handles + EXIF) |
| **Phase 3** | Text & Vietnamese IME | `render`, `app` | `cosmic-text` shaping/wrap + `winit::event::Ime` (`Preedit`/`Commit`) verified with Unikey/EVKey & macOS Telex |
| **Phase 4** | Export & Import | `freeink-io`, `app` | Vector PDF (`pdf-writer`, `/BM /Multiply`, `/SMask`), PNG/JPG 1×–3× + transparent + batch folder + clipboard (`arboard`), Import PDF (`pdfium-render`), DOCX (`zip` + `quick-xml`) |
| **Phase 5** | Full UI, i18n EN/VI & OS integration | `app`, `core` | Sidebar gallery, HSV color picker, Export modal, single-instance lock, `.freeink` file association, GitHub updater |
| **Phase 6** | Benchmarks, CI & optional `vello` backend | All | 200-page benchmark (`criterion`), signed Win/Mac installers (~12–20 MB), optional GPU compute `PageRenderer` |

---

## 5. Planner (Neon High) ↔ Worker (Helium Medium) Rules

### Planner (Neon High)
- Pins compatible crate versions in `freeink-rs/Cargo.toml`.
- Designs public `trait`s, coordinate invariants, and `unsafe` FFI boundaries (`win32.rs`, IME).
- Breaks work into single-crate / single-module tickets (≤ 400 LOC) with explicit test gates.
- Reviews when a Worker hits the same borrow-checker/FFI issue twice or after real-hardware stylus testing.

### Worker (Helium Medium)
- Implements one ticket at a time without modifying pinned versions or trait signatures.
- Runs the local verification gate before reporting completion:
  ```bash
  cd freeink-rs
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  ```
- Re-runs `node scripts/record-rust-fixtures.cjs` only when reference JS behavior intentionally changes.

---

## 6. First-Time Setup on Your Machine

Install Rust (`rustup`):
- **macOS / Linux:** `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`
- **Windows:** Download `rustup-init.exe` from https://rustup.rs (with MSVC Build Tools).

Verify fixtures, run all Rust tests/gates, and launch the Phase 0 prototype:
```bash
cd /path/to/freeink
node scripts/record-rust-fixtures.cjs
cd freeink-rs
cargo test --workspace
cargo run -p freeink-app --release
```
