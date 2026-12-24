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
      await page.click('.tour-next');
      assert.equal(new URL(page.url()).hash, '#' + id);
      assert.equal(await page.getAttribute('[aria-current="step"]', 'data-step'), id);
      await page.locator('.tour-screen img').evaluate(img => img.decode());
      const box = await page.locator('.spotlight').boundingBox();
      const frame = await page.locator('.tour-screen').boundingBox();
      assert(box.width && box.height && box.x >= frame.x && box.y >= frame.y &&
        box.x + box.width <= frame.x + frame.width && box.y + box.height <= frame.y + frame.height, id + width);
      await page.click('.tour-screen');
      assert(await page.isHidden('.spotlight'));
      await page.click('.tour-view');
      assert(await page.isVisible('.spotlight'));
    }
    await page.click('.tour-next');
    assert(await page.isHidden('.spotlight'));
  }

  await page.goto(root + '?lang=vi');
  await page.click('a[href="features.html#pdf"]');
  assert.equal(await page.getAttribute('.tour-screen img', 'src'), 'assets/tour-pdf-vi.png');
  await page.click('[data-lang="en"]');
  assert.equal(await page.getAttribute('.tour-screen img', 'src'), 'assets/tour-pdf.png');
  await page.click('[data-step="word"]');
  await page.keyboard.press('ArrowLeft');
  assert.equal(new URL(page.url()).hash, '#pdf');
  await page.keyboard.press('Escape');
  assert(await page.isHidden('.spotlight'));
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
