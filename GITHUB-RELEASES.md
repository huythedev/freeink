# Publish a FreeInk release

1. Change the version in `freeink-rs/Cargo.toml` and `package.json`, and write `RELEASE-NOTES.md`.
2. Open [Actions → Publish FreeInk Release](https://github.com/huythedev/freeink/actions/workflows/rust-release.yml), click **Run workflow**, choose the branch and enter the version.
3. To only build and test, turn **Publish** off.

Nothing is published unless every step passes:

1. Build and test the native app for Windows and Mac.
2. Put the Windows app inside the last Electron version (`bridge.js`) and build its `.exe` and `.msi`.
3. On a clean Windows, install the released v1.0.1, fill it with notes, press its own Update button, and check that every note arrives in the new app. The same for the MSI, and for the native app updating itself (`scripts/test-update.mjs`). Screenshots are in the run's artifacts.
4. Check the files, then publish the release as Latest.

## Rules that keep updates working

- **Every release marked Latest needs `latest.yml` and the `FreeInk-<version>-x64.exe` with its `.blockmap`.** Without them the Update button of every old Electron installation breaks. The workflow checks this. Do not make releases by hand.
- The native app looks for `FreeInk-<version>-rust-windows-x64.exe` and `FreeInk-<version>-rust-macos-arm64.zip`. Do not rename them. It also offers prereleases.
- Do not change `build.appId` (`org.freeink.prototype`), the MSI upgrade code or the address `127.0.0.1:17873` in the Electron app. Old notes would no longer be found.
- Never reuse a version. If a release is bad, publish a higher one.

The files are not signed. See [CODE-SIGNING.md](CODE-SIGNING.md).
