# FreeInk product website (GitHub Pages)

This branch intentionally contains **only the static product website**, not the application's source files. Application development and releases continue on `main`.

**Expected URL:** https://huythedev.github.io/freeink/

## Enable GitHub Pages once

1. Open `https://github.com/huythedev/freeink/settings/pages` as a repository admin.
2. Under **Build and deployment** set **Source: Deploy from a branch**.
3. Select **Branch: `gh-pages`** and folder **`/(root)`**, then click **Save**.
4. Wait for the Pages deployment and open the URL above. GitHub Pages may take a few minutes to publish.

The connected GitHub integration used to publish this branch does **not** expose repository Pages settings, so initial deployment source selection must be completed by the repository admin in GitHub's UI.

## Files

- `index.html` — accessible responsive landing page with English/Vietnamese copy.
- `styles.css` — design and responsive layout.
- `main.js` — language switch, mobile navigation, current release detection with safe fallback.
- `assets/freeink-editor.png`, `assets/freeink-editor-vi.png` — captures of the real app (version 1.1.1) with an example note, shown for each language.
- `assets/favicon.svg` — vector logo.
- `.nojekyll`, `404.html`, `robots.txt`, `sitemap.xml` — static publishing metadata.

## Updating downloads

The page asks GitHub's public Releases API for the newest release and picks `FreeInk-<version>-rust-windows-x64.exe`, `FreeInk-<version>-rust-macos-arm64.pkg` and `FreeInk-<version>-x64.msi` by filename, so a new release needs no change here. If an API request fails, links fall back to v1.1.1. If a release lacks a file, its link opens the Releases page.

`FreeInk-<version>-x64.exe` is not offered: it only carries old Electron installations over to the native app.

The builds are currently **unsigned**. Do not remove the first-launch warning until signed binaries are publicly available.

## Development

Serve the folder with `python -m http.server 8080`, then open `http://localhost:8080`. No Node or external build tools are required. Before editing the website, switch to branch `gh-pages` so application `main` stays separate.
