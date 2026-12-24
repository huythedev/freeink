# FreeInk website

[Home](https://huythedev.com/freeink/) · [Feature tour](https://huythedev.com/freeink/features.html) · [Guide](https://huythedev.com/freeink/guide.html) · [Upgrade](https://huythedev.com/freeink/upgrade.html) · [Changelog](https://huythedev.com/freeink/changelog.html)

GitHub Pages publishes the root of `gh-pages`. The app and its [release instructions](https://github.com/huythedev/freeink/blob/main/docs/GITHUB-RELEASES.md) live on `main`.

## Preview

Run `python3 -m http.server 8080 --bind 127.0.0.1` in this directory and open [localhost](http://127.0.0.1:8080/). No build step is needed. Check desktop and phone widths with `?lang=en` and `?lang=vi`.

Each page has English HTML. Shared labels use `data-i18n` keys from `main.js`. Page-specific text uses `data-vi` on a text-only element. Keep the same navigation, footer and language controls on all five pages. Keep `assets/favicon.svg` identical to [the app logo](https://github.com/huythedev/freeink/blob/main/assets/app.svg).

When changing `styles.css` or `main.js`, bump the corresponding `?v=` value on all five pages. For changes to `tour.js`, bump its URL in `features.html`. Browsers can cache those files longer than the HTML.

## Feature tour

The tour uses native FreeInk 1.8.0 screenshots with sample notes. Each button in `features.html` points to a pair of English and Vietnamese images in `assets/`. Its `data-box` gives the left edge, top edge, width and height in pixels on the original 1300 × 900 image. Keep the instructions in the same order as the buttons. Link to a step with its `data-step` name, for example [the PDF exercise](https://huythedev.com/freeink/features.html#pdf).

After changing the editor layout, check each highlight in both languages. With Chrome installed and the Playwright package available to Node, run `node tests/site.cjs` from this folder. The test serves files directly to the browser without a server or network access.

## After a release

1. Compare the tags and the published release notes. Add a bilingual article to `changelog.html`, newest first, with a stable ID such as `v1.1.1`. Use the GitHub publication date in UTC. Label source-only tags separately. Move the latest badge and update the homepage announcement and versioned download links in the main branch README.
2. Check the guide and upgrade instructions against the app. Update the download fallbacks in `index.html` and test with the API blocked. Keep the unsigned build warning until the release files are signed.
3. Test the latest release with the API enabled. The homepage chooses the Windows installer (`-setup.exe`), the portable EXE (`-rust-windows-x64.exe`), the Apple silicon PKG and the migration MSI by filename. `FreeInk-V-x64.exe` serves the old updater. Missing assets should link to GitHub Releases.
4. Check internal links, `sitemap.xml`, the mobile menu and the deployed site after pushing. Keep local links relative so the site works under `/freeink/`.
