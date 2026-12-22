# Legacy Electron and browser editions

The last full Electron editor was **1.0.1**. Current development happens in [freeink-rs](../freeink-rs/). For transferring notebooks, use the [upgrade guide](https://huythedev.com/freeink/upgrade.html).

## Opening an old library

- **Installed Windows EXE** — Use **Updates → Download update → Restart to update** in the old editor. The migration installer copies the notes to the native app.
- **Installed Windows MSI** — Close FreeInk and install the new MSI. The EXE update feed cannot upgrade an MSI installation.
- **Mac** — Back up all notes in the old app. On Apple silicon, install the native PKG and import the backup. The [1.0.1 universal app](https://github.com/huythedev/freeink/releases/tag/v1.0.1) remains available for Intel Macs.
- **Standalone HTML or browser** — Return to the original file or local address in the same browser profile. Export editable backups before clearing browser data or moving to a new computer. Open the files in the native editor.

Keep the original library and a backup until you have checked the transferred notes. Importing a full backup adds copies to the destination library.

## Reproducing old behavior

Run `npm ci` from the repository root with Node.js 22. Use `npm start` for Electron or `npm run dev` for the browser preview at `http://127.0.0.1:17873`. The standalone file opens directly and lacks desktop updates and PDF/DOCX import. Regenerate it with `npm run build:standalone` after intentional changes to the legacy editor.

The old editor used IndexedDB and rendered imported PDF pages as images. The native app uses SQLite and can retain original PDF vectors when importing the original document. Converting an old notebook cannot recover vector data already flattened into an image.

[Historical feature and build notes](https://github.com/huythedev/freeink/blob/v1.1.1/README.md) · [Migration tests](../scripts/test-update.mjs) · [Release checklist](../GITHUB-RELEASES.md)
