# Publishing FreeInk

Use [Publish FreeInk Release](https://github.com/huythedev/freeink/actions/workflows/rust-release.yml) for the native app and the installers that move older Windows users to it. The [workflow](../.github/workflows/rust-release.yml) publishes all eight files together.

## Prepare the release

1. Choose the next version by [Semantic Versioning](https://semver.org): raise the last number for fixes only (`1.2.1`), the middle one for new features (`1.3.0`), and the first one when notes, files or updates of older versions stop working (`2.0.0`). Check both Git tags and GitHub Releases. Never reuse a version, even if its release has been removed.
2. Update `[workspace.package]` in [Cargo.toml](../freeink-rs/Cargo.toml) and its lockfile. Keep the workflow’s version default in sync. The workflow stamps its build checkout only.
3. Update [RELEASE-NOTES.md](RELEASE-NOTES.md) in English and Vietnamese. Include changes since the previous release, upgrade instructions, file names and known limitations. This file becomes the GitHub release body.
4. Run the [developer checks](DEVELOPING.md#build-and-test) and review [signing status](CODE-SIGNING.md). Commit the release changes to the branch you intend to publish.

## Test and publish

Open **Run workflow**, select the branch and enter the version without a leading `v`. Clear **Publish** for a test run. The form enables publishing by default.

- Windows and macOS build and test the Rust workspace. The Mac job packages the app and the updater archive.
- Two Windows jobs test native self-update and the native installer.
- The installers for old Electron users come from the last release, unchanged. The app inside them then updates itself. After changing anything in [legacy-electron](../legacy-electron/), enable **bridge**: this rebuilds them and tests the released 1.0.1 EXE updater and an MSI upgrade from 1.0.1.
- Inspect the `update-test-pictures-*` artifacts if a job fails.
- The final job checks all eight files and verifies the path and SHA-512 in `latest.yml`. With **Publish** enabled, it creates a draft at the workflow commit, then publishes it as **Latest**.

## Required files

Replace `V` with the version number, without `v`. `B` is the version whose release last had **bridge** enabled. Name that MSI in the release notes.

| File | Used by |
| --- | --- |
| `FreeInk-V-setup.exe` | New Windows installations |
| `FreeInk-V-rust-windows-x64.exe` | The native updater, and Windows users who do not want to install |
| `FreeInk-V-rust-macos-arm64.pkg` | New Apple silicon installations |
| `FreeInk-V-rust-macos-arm64.zip` | Native Mac updater |
| `FreeInk-B-x64.exe` | Installed Electron EXE users migrating through Updates |
| `FreeInk-B-x64.exe.blockmap` | Electron installer updates |
| `latest.yml` | Electron updater metadata |
| `FreeInk-B-x64.msi` | Existing MSI installations |

Only one EXE may have `rust-windows` in its name, because installed apps replace themselves with it. Keep the Windows app ID `org.freeink.prototype`, the MSI upgrade code in `legacy-electron/package.json` and the Electron storage origin `127.0.0.1:17873` stable. Changing them can break upgrades or hide old notebooks. The native updater also considers prereleases with matching assets.

## After publishing

The summary of the workflow run shows [how much the app has grown](../freeink-rs/scripts/size-report.sh): lines of code, libraries and the size of the Windows program. It warns when one of them grew by more than 10%. Then look for code or libraries that could go, or explain the growth in the commit.

Check [Latest](https://github.com/huythedev/freeink/releases/latest) and both native downloads. A release is finished when these three are done, too:

1. [Measure it](PERFORMANCE-AUDIT.md#measurements), about 5 minutes. Every version goes onto the Performance page, also one that got slower.
2. Follow the [website checklist](https://github.com/huythedev/freeink/blob/gh-pages/README.md#after-a-release): the changelog with the main numbers, the texts of the Performance page, the user guide and the download fallbacks, in English and Vietnamese.
3. Bring the documents here up to date. The README has no version numbers: it links to the website, which is the only place for the user guide.

If a published version needs a fix, release a higher version.
