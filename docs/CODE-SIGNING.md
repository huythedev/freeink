# Signing status for FreeInk

FreeInk is distributed without a verified publisher signature. Windows or macOS may warn when you first open it. Use the [official download page](https://freeink.huythedev.com/#download) or [GitHub Releases](https://github.com/freeink-app/freeink/releases). If you cannot verify the source, stop before opening the file. Keep your operating system’s security protections enabled.

## What the release workflow does

[Publish FreeInk Release](../.github/workflows/rust-release.yml) builds both the native app and the migration installer.

| Output | Current workflow |
| --- | --- |
| Native Windows installer and EXE | Copies the compiled executable and packs it with Inno Setup. No Windows signing step runs for these files. |
| Windows migration EXE | The bridge job passes the optional `WIN_CSC_LINK` and `WIN_CSC_KEY_PASSWORD` secrets to electron-builder. These settings cover this installer only. |
| Microsoft Store package | Not signed here. The Store signs it with its own certificate, so Windows does not warn about it. Only the test package gets a certificate, made on the test computer and never kept. |
| Apple silicon app, DMG and ZIP | Signs the app ad hoc, because macOS calls a downloaded app without any signature damaged. The workflow has no Developer ID signing or notarization step. |

The release job verifies the Electron installer against the hash in `latest.yml`. That check compares the installer with its update metadata. It does not identify a publisher.

## Maintainer checks

- Keep signing credentials in protected Actions secrets. Never put certificates or passwords in the repository or build logs.
- Inspect the native Windows executable and the migration installer independently. In PowerShell, run `Get-AuthenticodeSignature .\FreeInk-*.exe` in the download directory.
- For a future Mac signing integration, check the app inside the updater ZIP as well as the one in the DMG. Use `codesign --verify --deep --strict --verbose=2 FreeInk.app` and `spctl --assess --type exec --verbose FreeInk.app`.
- Test first launch and updates on clean machines. Change the warnings in the README, release notes and website only after verifying the distributed files for each platform.

See [Microsoft SmartScreen guidance](https://learn.microsoft.com/windows/apps/package-and-deploy/smartscreen-reputation), [Apple Developer ID](https://developer.apple.com/developer-id/) and [the release checklist](GITHUB-RELEASES.md).
