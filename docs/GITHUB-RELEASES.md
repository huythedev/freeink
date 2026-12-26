# Publishing FreeInk

Use [Publish FreeInk Release](https://github.com/freeink-app/freeink/actions/workflows/rust-release.yml) for the native app and the installer that moves older Windows users to it. The [workflow](../.github/workflows/rust-release.yml) publishes all seven files together.

## Prepare the release

1. Choose the next version by [Semantic Versioning](https://semver.org): raise the last number for fixes only (`1.2.1`), the middle one for new features (`1.3.0`), and the first one when notes, files or updates of older versions stop working (`2.0.0`). Check both Git tags and GitHub Releases. Never reuse a version, even if its release has been removed.
2. Update `[workspace.package]` in [Cargo.toml](../freeink-rs/Cargo.toml) and its lockfile. Keep the workflow’s version default in sync. The workflow builds only this version, with exactly the libraries of the lockfile.
3. Update [RELEASE-NOTES.md](RELEASE-NOTES.md) in English and Vietnamese. Include changes since the previous release, update instructions, file names and known limitations. This file becomes the GitHub release body.
4. Run `cargo audit` in `freeink-rs` and look at every library with a known hole. The actions in the [workflows](../.github/workflows/) are pinned to a commit, so that nobody else can change them. Move them to newer ones from time to time.
5. Run the [developer checks](DEVELOPING.md#build-and-test) and review [signing status](CODE-SIGNING.md). Commit the release changes to the branch you intend to publish.

## Test and publish

Open **Run workflow**, select the branch and enter the version without a leading `v`. Clear **Publish** for a test run. The form enables publishing by default.

- Windows and macOS build and test the Rust workspace. The Mac job packages the app and the updater archive.
- Three Windows jobs test native self-update, the native installer, for one user and for all users, and the [Microsoft Store](#microsoft-store) package. The runner has no question for an administrator: try that by hand after changing it.
- The installer for old Electron users comes from the last release, unchanged. The app inside it then updates itself. After changing anything in [legacy-electron](../legacy-electron/), enable **bridge**: this rebuilds it and tests the released 1.0.1 with its own Update button.
- Inspect the `update-test-pictures-*` artifacts if a job fails.
- The final job checks all seven files and verifies the path and SHA-512 in `latest.yml`. With **Publish** enabled, it creates a draft at the workflow commit, then publishes it as **Latest**.

## Required files

Replace `V` with the version number, without `v`. `B` is the version whose release last had **bridge** enabled.

| File | Used by |
| --- | --- |
| `FreeInk-V-setup.exe` | New Windows installations, and updates of those for all users |
| `FreeInk-V-rust-windows-x64.exe` | The native updater, and Windows users who do not want to install |
| `FreeInk-V-rust-macos-arm64.dmg` | New Apple silicon installations |
| `FreeInk-V-rust-macos-arm64.zip` | Native Mac updater |
| `FreeInk-B-x64.exe` | Installed Electron EXE users migrating through Updates |
| `FreeInk-B-x64.exe.blockmap` | Electron installer updates |
| `latest.yml` | Electron updater metadata |

Only one EXE may have `rust-windows` in its name, because installed apps replace themselves with it. Keep the Windows app ID `org.freeink.prototype` and the Electron storage origin `127.0.0.1:17873` stable. Changing them can break updates or hide old notebooks. The native updater also considers prereleases with matching assets.

## After publishing

The summary of the workflow run shows [how much the app has grown](../freeink-rs/scripts/size-report.sh): lines of code, libraries and the size of the Windows program. It warns when one of them grew by more than 10%. Then look for code or libraries that could go, or explain the growth in the commit.

Check [Latest](https://github.com/freeink-app/freeink/releases/latest) and both native downloads. A release is finished when these three are done, too:

1. [Measure it](PERFORMANCE-AUDIT.md#measurements), about 5 minutes. Every version goes onto the Performance page, also one that got slower.
2. Follow the [website checklist](https://github.com/freeink-app/freeink/blob/gh-pages/README.md#after-a-release): the changelog with the main numbers, the texts of the Performance page, the user guide and the download fallbacks, in English and Vietnamese.
3. Bring the documents here up to date. The README has no version numbers: it links to the website, which is the only place for the user guide.

If a published version needs a fix, release a higher version.

## The old address

Until 1.16.1, the repository was `huythedev/freeink` and the website `huythedev.com/freeink/`. Apps up to that version know only these addresses, and update because GitHub leads from the old repository to this one. **Never create a repository `huythedev/freeink` again:** that ends the redirect, and those apps would never find another update. Keep the redirect of the website, too: they open their help through it.

## Microsoft Store

GitHub is the fast channel, the Microsoft Store the stable one. [Microsoft Store](https://github.com/freeink-app/freeink/actions/workflows/microsoft-store.yml) is a workflow of its own, started by hand. It never builds the app: it takes the EXE of a published release, checks its digest and puts it into an MSIX package. So the Store gets exactly the program that people have used. The files on GitHub do not change, and the package is not one of them.

### Send a version

1. Wait three days after the release on GitHub and read the reports. If something is wrong, release a fix: its three days begin anew. [store-ready.sh](../freeink-rs/scripts/store-ready.sh) refuses versions that are younger than 72 hours, not the latest one, or older than 1.16.0, which do not know the Store.
2. Run the workflow with the version. Without **submit**, it only packs and tests, for any age.
3. Run it with **submit**. Microsoft reviews the package and then updates everybody. This can take some days.

Each run installs the package on a clean Windows, updates and uninstalls it ([test](../freeink-rs/scripts/test-update.mjs), mode `store`), and runs the Windows App Certification Kit, with which Microsoft checks packages, too. Its optional test *Blocked executables* fails: the program contains the name `cmd.exe`, from Rust’s standard library and from its own updater, which does not run in the package. That only matters to Windows in S mode. The artifact has the package, the report of the kit and pictures.

### Set it up once

Only the owner of the project can do this, because it needs their identity.

1. Open a free individual [developer account](https://storedeveloper.microsoft.com). Microsoft asks for an identity document and a selfie. The name of the publisher is public. An individual account cannot become one of a company later.
2. In [Partner Center](https://partner.microsoft.com/dashboard), create an **MSIX or PWA app** and reserve the name **FreeInk**. If it is taken, reserve another one and change `DisplayName` in [AppxManifest.xml](../freeink-rs/installer/AppxManifest.xml) to it, in both places.
3. Copy the values under **Product identity** into the repository (**Settings → Secrets and variables → Actions → Variables**). They are public:

   | Variable | In Partner Center |
   | --- | --- |
   | `STORE_IDENTITY_NAME` | Package/Identity/Name |
   | `STORE_PUBLISHER` | Package/Identity/Publisher, begins with `CN=` |
   | `STORE_PUBLISHER_NAME` | Package/Properties/PublisherDisplayName |
   | `STORE_PRODUCT_ID` | Store ID, 12 characters |

4. Run the workflow without **submit** and download the package. **The first submission is made by hand**, because Microsoft’s tool can only update an app that is already in the Store:

   - **Pricing and availability:** free, all markets.
   - **Properties:** category Productivity, privacy policy `https://freeink.huythedev.com/privacy.html`, website `https://freeink.huythedev.com/`, support `https://freeink.huythedev.com/report.html`.
   - **Age ratings:** answer the questions. The app has no chat, purchases, ads or location. It can send a message to its developer, and notes to a server that the user chose, encrypted, if they turn that on.
   - **Packages:** the `.msix`, for desktop only.
   - **Store listings:** English and Vietnamese, each with a description and at least one screenshot (1366 × 768 or larger) of the present version. Say what it does, without the names of other apps. Add this sentence: “Uninstalling FreeInk keeps your notes in the folder FreeInk Notes of your user account.”
   - **Submission options:** the reason for `runFullTrust` is below.
   - **Notes for certification:** “No account is needed. The app works offline. The optional FreeInk Cloud needs a server of the user’s own and is off. Notes are kept in %USERPROFILE%\FreeInk Notes, so that they stay after uninstalling. If FreeInk was installed from its website before, the first start copies its notes and does not change them. From the Store, the app does not update itself: when the Store has a new version, a button opens its page there.”

   > FreeInk is a desktop program written in Rust. It needs runFullTrust to run as a Win32 app: it reads the pressure of drawing tablets, prints through the Windows print spooler, and opens and saves the files that the user chooses. It does not run as an administrator, install services or drivers, or change Windows settings.

5. For later versions, connect the workflow. In Partner Center under **Account settings → Tenants**, link or create a Microsoft Entra tenant. Under **User management → Microsoft Entra applications**, add an application with the role **Manager**, open it and choose **Add new key**. In the repository, create the environment `microsoft-store` (**Settings → Environments**), add yourself under **Required reviewers**, and store these secrets in it: `PARTNER_CENTER_TENANT_ID`, `PARTNER_CENTER_SELLER_ID`, `PARTNER_CENTER_CLIENT_ID`, `PARTNER_CENTER_CLIENT_SECRET`. The key expires: note the date.
6. When the app is in the Store, add it to the website and the README. Not before.

Check the [Store policies](https://learn.microsoft.com/windows/apps/publish/store-policies) again when they change or when the app gets a new ability. The app was compared with version 7.20 on 26 December 2026. How the app behaves there is described in the [developer guide](DEVELOPING.md#in-the-microsoft-store).
