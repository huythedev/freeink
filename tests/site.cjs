// Run with Node and Playwright from the website root. Keep the test offline.
const assert = require('node:assert/strict');
const { chromium } = require('playwright');

async function check(page) {
  const errors = [], reports = [];
  page.on('pageerror', error => errors.push(error.message));
  const root = 'https://local.test/freeink/';
  await page.route('**/*', route => {
    const url = new URL(route.request().url());
    if (!url.href.startsWith(root)) return route.abort();
    if (url.href === root + 'api/report') {
      reports.push(route.request().postDataJSON());
      return route.fulfill({ status: reports.length === 1 ? 502 : 204 });
    }
    return route.fulfill({ path: url.pathname.slice('/freeink/'.length) || 'index.html' });
  });

  for (const width of [320, 390, 768, 1024, 1440]) {
    await page.setViewportSize({width, height: 820});
    for (const file of ['', 'guide.html', 'upgrade.html', 'changelog.html', 'performance.html', 'report.html', 'privacy.html', 'features.html']) {
      await page.goto(root + file + '?lang=en');
      const texts = [];
      for (const lang of ['vi', 'en']) {
        if (width <= 800) await page.click('.menu-toggle');
        await page.click('[data-lang="' + lang + '"]');
        assert.equal(await page.getAttribute('html', 'lang'), lang);
        texts.push(await page.locator('[data-i18n], [data-vi]').allTextContents());
        assert.equal(await page.getAttribute('.menu-toggle', 'aria-expanded'), 'false');
        assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth &&
          [...document.querySelectorAll('h2')].every(el => el.scrollWidth <= el.clientWidth + 1)), file + width);
      }
      const same = texts[0].filter((text, i) => text === texts[1][i]);
      assert.deepEqual(same, [], 'not translated: ' + file);
      if (!file) {
        const hero = await page.locator('#preview-image').boundingBox();
        assert(hero.x >= 0 && hero.x + hero.width <= width);
      }
    }
    const steps = await page.locator('[data-step]').evaluateAll(nodes => nodes.map(n => n.dataset.step));
    assert.equal(steps.length, 7);
    for (const id of steps) {
      await page.click('.film-next');
      await page.waitForSelector(`[data-step="${id}"][aria-current="step"]`);
      assert.equal(new URL(page.url()).hash, '#' + id);
      assert.equal(await page.locator('.shot:visible').count(), 1, id + width);
      const text = await page.locator(`[data-shot="${id}"]`).boundingBox();
      const dock = await page.locator('.dock').boundingBox();
      assert(text.x >= 0 && text.x + text.width <= width && text.y + text.height < dock.y, id + width);
      assert(dock.x >= 0 && dock.x + dock.width <= width, 'dock' + width);
    }
  }

  await page.goto(root + '?lang=vi');
  await page.click('a[href="features.html#pdf"]');
  await page.waitForSelector('[data-step="pdf"][aria-current="step"]');
  assert.equal(await page.getAttribute('[data-plate="pdf"]', 'src'), 'assets/tour/pdf-vi.webp');
  await page.click('[data-lang="en"]');
  assert.equal(await page.getAttribute('[data-plate="pdf"]', 'src'), 'assets/tour/pdf-en.webp');
  assert(await page.locator('[data-plate]').evaluateAll(nodes => Promise.all(nodes.map(n => n.decode())).then(() => true)));
  await page.click('[data-step="word"]');
  await page.waitForSelector('[data-step="word"][aria-current="step"]');
  await page.keyboard.press('ArrowLeft');
  await page.waitForSelector('[data-step="pdf"][aria-current="step"]');
  await page.keyboard.press('Escape');
  await page.waitForFunction(() => !location.hash);
  assert(await page.isVisible('[data-shot="intro"]'));

  // Every chart is drawn from performance.json, and a choice of versions reaches the table and the curves.
  await page.goto(root + 'performance.html?lang=vi');
  await page.waitForSelector('.bars');
  assert.equal(await page.locator('.chart:empty, [data-machine]:empty').count(), 0);
  assert.equal(await page.locator('.race').count(), 6);
  assert(await page.locator('.race .tiles').evaluateAll(all => all.every(tiles => tiles.childElementCount)));
  await page.click('.all-numbers > summary');
  assert(!/undefined|NaN/.test(await page.innerText('main')));
  await page.locator('[data-compare] select').first().selectOption('1.1.0');
  assert.equal(await page.locator('[data-growth]:not([data-plain]) select').first().inputValue(), '1.1.0');
  for (const figure of await page.locator('.chart').all()) {
    for (const id of await figure.locator('[data-pick]').evaluateAll(all => all.map(b => b.dataset.pick))) {
      const button = figure.locator(`[data-pick="${id}"]`);
      if (!await button.count()) continue;
      await button.click();
      assert(!/undefined|NaN/.test(await figure.innerText()), id);
      assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), id);
    }
  }
  await page.locator('[data-trend] svg').focus();
  await page.keyboard.press('ArrowLeft');
  assert(await page.isVisible('[data-trend] .tip'));

  // Search engines are told the version that the page offers.
  await page.goto(root);
  const app = JSON.parse(await page.locator('[type="application/ld+json"]').textContent());
  assert((await page.getAttribute('#download-exe', 'href')).includes(`/v${app.softwareVersion}/`));

  // The cards of the home page: each shows the end of its scene when motion is reduced, and leads to its feature.
  await page.goto(root + '?lang=vi');
  const scenes = await page.locator('.feature-card').evaluateAll(cards => cards.map(card =>
    [card.querySelector('[data-scene]').dataset.scene, new URL(card.href).hash.slice(1)]));
  assert.equal(scenes.length, 6);
  for (const [scene, feature] of scenes) assert.equal(scene, feature);
  assert.equal(await page.locator('.view [data-plate$="word2"]').getAttribute('src'), 'assets/tour/word2-vi.webp');
  const inked = () => page.locator('.view .ink').evaluateAll(all => all.map(canvas =>
    canvas.getContext('2d').getImageData(0, 0, canvas.width, canvas.height).data.some(value => value)));
  assert.deepEqual(await inked(), [true, true, true, true]);
  assert.equal(await page.locator('.nib:visible').count(), 0);

  // With motion, the window at the top writes by itself, and a card when it comes into view.
  await page.emulateMedia({reducedMotion: 'no-preference'});
  await page.goto(root);
  await page.waitForSelector('.hero-window .nib', {state: 'visible'});
  assert.equal(await page.locator('[data-scene="word"] .nib:visible').count(), 0);
  await page.locator('[data-scene="word"]').scrollIntoViewIfNeeded();
  await page.waitForSelector('[data-scene="word"] .nib', {state: 'visible'});

  // With motion, a feature plays by itself until somebody scrolls.
  await page.goto(root + 'features.html');
  await page.click('.film-start');
  await page.waitForSelector('[data-step="ink"][aria-current="step"]');
  await page.waitForSelector('.nib', {state: 'visible'});
  await page.mouse.wheel(0, 30);
  await page.waitForTimeout(700);
  const stopped = await page.evaluate(() => scrollY);
  await page.waitForTimeout(300);
  assert.equal(await page.evaluate(() => scrollY), stopped);

  // A link to one answer opens it.
  await page.goto(root + 'report.html?lang=vi#deleted');
  await page.waitForSelector('details[open] #deleted', {state: 'visible'});
  await page.fill('#report-message', 'Bút không vẽ');
  await page.click('#report button');
  await page.waitForFunction(() => document.querySelector('.report-status').textContent.startsWith('Chưa gửi được'));
  assert.equal(await page.inputValue('#report-message'), 'Bút không vẽ');
  await page.click('#report button');
  await page.waitForFunction(() => document.querySelector('.report-status').textContent.startsWith('Đã gửi'));
  assert.equal(await page.inputValue('#report-message'), '');
  assert.deepEqual(reports[1], {source: 'website', message: 'Bút không vẽ', version: '', email: '', website: ''});
  assert.deepEqual(errors, []);
}

(async () => {
  const browser = await chromium.launch({channel: 'chrome'});
  try {
    const page = await browser.newPage({reducedMotion: 'reduce'});
    page.setDefaultTimeout(5000);
    await check(page);
    console.log('Mobile layout, language switching and feature tour passed.');
  } finally {
    await browser.close();
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
