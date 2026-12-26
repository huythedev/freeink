# Moving notes from the old Electron app

FreeInk up to 1.0.1 was an Electron app. Its users on Windows update to the package built here. It contains the native app, copies the old notes to it and opens it. After that, it only starts the native app. For users, see the [update guide](https://freeink.huythedev.com/upgrade.html).

| File | Job |
| --- | --- |
| `electron.js` | The window, and the messages when something fails |
| `bridge.js` | Installs and starts the native app, waits until it has saved the notes, and remembers that |
| `bridge.html`, `bridge-page.js` | Read the old notes, one at a time |
| `build/`, `scripts/` | The installer |

- The old notes are never changed or deleted. If moving fails, people can try again or install [1.0.1](https://github.com/freeink-app/freeink/releases/tag/v1.0.1), which opens with all their notes.
- Keep the address `127.0.0.1:17873`, and the app ID. Chromium finds the notes by that address, and Windows finds the old installation by the ID.
- Keep Electron at version 36, the one of 1.0.1. A newer Chromium could store the notes in a form that 1.0.1 cannot read. The window opens only the files in this folder, never the internet.

Run `npm ci` and `npm test` here with Node.js 22. `node freeink-rs/scripts/test-update.mjs bridge <native program>` moves sample notes on any system. A release with **bridge** enabled updates the real 1.0.1 on Windows.

There is no MSI any more. An old MSI installation cannot update itself, so its users make a backup and open it in the new app.

The old editor itself is at the [1.2.0 tag](https://github.com/freeink-app/freeink/tree/v1.2.0/legacy-electron). It rendered imported PDF pages as pictures, so moving a note cannot bring back their original quality.
