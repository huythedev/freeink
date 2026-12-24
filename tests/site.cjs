// Run with Node and Playwright from the website root. Keep the test offline.
const assert = require('node:assert/strict');
const { chromium } = require('playwright');

async function check(page) {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  const root = 'https://local.test/freeink/';
  await page.route('**/*', route => {
    const url = new URL(route.request().url());
    if (!url.href.startsWith(root)) return route.abort();
    return route.fulfill({ path: url.pathname.slice('/freeink/'.length) || 'index.html' });
  });

  for (const width of [320, 390, 768, 1024, 1440]) {
    await page.setViewportSize({width, height: 820});
    for (const file of ['', 'guide.html', 'upgrade.html', 'changelog.html', 'features.html']) {
      await page.goto(root + file + '?lang=en');
      for (const lang of ['vi', 'en']) {
        if (width <= 800) await page.click('.menu-toggle');
        await page.click('[data-lang="' + lang + '"]');
        assert.equal(await page.getAttribute('html', 'lang'), lang);
        assert.equal(await page.getAttribute('.menu-toggle', 'aria-expanded'), 'false');
        assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth &&
          [...document.querySelectorAll('h2')].every(el => el.scrollWidth <= el.clientWidth + 1)), file + width);
      }
      if (!file) {
        assert.equal(await page.locator('.closing-star').count(), 0);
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

  // With motion, a feature plays by itself until somebody scrolls.
  await page.emulateMedia({reducedMotion: 'no-preference'});
  await page.click('.film-start');
  await page.waitForSelector('[data-step="ink"][aria-current="step"]');
  await page.waitForSelector('.nib', {state: 'visible'});
  await page.mouse.wheel(0, 30);
  await page.waitForTimeout(700);
  const stopped = await page.evaluate(() => scrollY);
  await page.waitForTimeout(300);
  assert.equal(await page.evaluate(() => scrollY), stopped);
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
