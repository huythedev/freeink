# FreeInk website

[Home](https://freeink.huythedev.com/) · [Feature tour](https://freeink.huythedev.com/features.html) · [Guide](https://freeink.huythedev.com/guide.html) · [Update](https://freeink.huythedev.com/upgrade.html) · [Performance](https://freeink.huythedev.com/performance.html) · [Support](https://freeink.huythedev.com/report.html) · [Changelog](https://freeink.huythedev.com/changelog.html)

GitHub Pages publishes the root of `gh-pages` at the address in `CNAME`. Until 1.16.1, that was `huythedev.com/freeink/`: a redirect rule at Cloudflare leads from there to here, and older apps open their help through it, so keep it. The app and its [release instructions](https://github.com/freeink-app/freeink/blob/main/docs/GITHUB-RELEASES.md) live on `main`.

## Preview

Run `python3 -m http.server 8080 --bind 127.0.0.1` in this directory and open [localhost](http://127.0.0.1:8080/). No build step is needed. Check desktop and phone widths with `?lang=en` and `?lang=vi`.

Each page has English HTML. Shared labels use `data-i18n` keys from `main.js`. Page-specific text uses `data-vi` on a text-only element. Keep the same navigation, footer and language controls on all eight pages. Keep `assets/favicon.svg` identical to [the app logo](https://github.com/freeink-app/freeink/blob/main/assets/app.svg).

When changing `styles.css` or `main.js`, bump the corresponding `?v=` value on all eight pages. For changes to `tour.js`, `home.js`, `ink.js` or `performance.js`, bump the URL in the pages that load it. Browsers can cache those files longer than the HTML.

## Feature tour

The scroll position of `features.html` plays a film. `tour.js` draws any moment of it: 0 to 1 is the opening, then one unit for each feature. The lists `CAMERA`, `SPOTS`, `CLICKS` and `pointerKeys` say what is shown when, in pixels of the 1300 × 900 app window. With reduced motion, each feature is one still picture.

`assets/tour/` holds layers of the real app at twice that size, in English and Vietnamese: whole windows, and cut-outs of the toolbar, papers, dialogs and worksheet questions. They have no ink: the page writes it, with the strokes in `tour.js`. Link to a feature with its `data-step` name, for example [the PDF exercise](https://freeink.huythedev.com/features.html#pdf).

`ink.js` holds that handwriting and the exported page. The home page uses it too: `home.js` plays one scene in the window at the top and one in each feature card, from the same layers. A scene plays when it comes into view and again under the mouse. The other movement on the site is CSS at the end of the home page styles; browsers without scroll-driven animations show the page at rest.

After changing the editor layout, take the layers again and look at each feature in both languages. With Chrome installed and the Playwright package available to Node, run `node tests/site.cjs` from this folder. The test serves files directly to the browser without a server or network access.

## Support

Write the home page, the guide and the support page for people who know little about computers: short steps, the words on the buttons, no technical terms. What few people need goes under “More details”.

`report.html` answers the usual problems, and sends its form to `api/report`, a Cloudflare Worker in front of this site. Its code and setup are in [report-server](https://github.com/freeink-app/freeink/tree/main/report-server) on `main`. It does not run in a local preview.

`privacy.html` must stay true: the Microsoft Store needs it. Change it, and its date, when the app or the site sends something new.

The blurred Microsoft Store button on the home page (`.store-soon`) is not a link. When the app is in the Store, make it one and remove the blur and the badge.

## Performance

`performance.json` holds every single result, and nothing else on the site repeats it: `performance.js` works out the middle values and draws all charts and tables of `performance.html` from it. To add a release, run this in a checkout of `main`. It takes about five minutes and opens the app a few times:

```sh
node bench/run.mjs <work folder> <this folder>/performance.json 1.16.0
```

Measure with the same screen as before (60 Hz): on another one, start, memory and pictures a second are different. If a number looks odd, run both versions in turns before you publish it. The version then appears in every chart, and the races at the top compare it with the last Electron version. Keep that part for everybody: the six tasks that people do the most, on an ordinary page. All details belong into “All measurements”, which starts closed. Compare new results only with ones from the same computer. Read the texts under [Why it is faster](https://freeink.huythedev.com/performance.html#why), What is still slow, and the lists in All measurements again: these are written by hand. [How the measurements work](https://github.com/freeink-app/freeink/blob/main/docs/PERFORMANCE-AUDIT.md) is described on `main`.

## After a release

1. Compare the tags and the published release notes. Add a bilingual article to `changelog.html`, newest first, with a stable ID such as `v1.1.1`. Use the GitHub publication date in UTC. Label source-only tags separately. Move the latest badge and update the homepage announcement. The README of `main` links here without version numbers.
2. Check the guide and update instructions against the app. `guide.html` is the only user guide there is. Update the download fallbacks and `softwareVersion` in `index.html` and test with the API blocked. Keep the steps for the warnings of Windows and macOS until the release files are signed.
3. Test the latest release with the API enabled. The homepage chooses the Windows installer (`-setup.exe`), the portable EXE (`-rust-windows-x64.exe`) and the Apple silicon DMG by filename. `FreeInk-V-x64.exe` serves the old updater. Missing assets should link to GitHub Releases.
4. Check internal links, `sitemap.xml`, the mobile menu and the deployed site after pushing. Keep local links relative.
