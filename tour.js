'use strict';
// The feature tour. The scroll position is the time of a film: 0 to 1 is the opening, then one
// unit for each feature. `render(p)` draws any moment, so the film also runs backwards.
// Positions are pixels of the 1300 x 900 app window in assets/tour, unless they say `page`.

const $ = selector => document.querySelector(selector);
const film = $('.film'), stage = $('.stage'), camera = $('.camera'), app = $('.app');
const shots = [...document.querySelectorAll('.shot')];
const steps = [...document.querySelectorAll('[data-step]')];
const plates = Object.fromEntries([...document.querySelectorAll('.app [data-plate]')].map(img => [img.dataset.plate, img]));
const ghosts = document.querySelectorAll('.ghost');
const calm = matchMedia('(prefers-reduced-motion: reduce)');
const END = steps.length + .95;     // the last moment
const SETTLED = .9;                 // where a feature has shown all it does

/** The values of a list of [moment, ...values] at p. */
function track(keys, p) {
  const i = keys.findIndex(key => key[0] > p);
  if (i === 0) return keys[0].slice(1);
  if (i < 0) return keys[keys.length - 1].slice(1);
  const t = move(p, keys[i - 1][0], keys[i][0]);
  return keys[i].slice(1).map((value, n) => mix(keys[i - 1][n + 1], value, t));
}

/* ---------- The film ---------- */

// [moment, x, y, width, height]: the part of the window that the camera shows.
const CAMERA = [
  [0, -20, -40, 1400, 1000], [.8, 0, -20, 1300, 940],
  [1.12, 232, 40, 470, 300], [1.22, 232, 40, 470, 300], [1.4, 430, 190, 720, 660], [1.96, 440, 200, 700, 640],
  [2.12, 300, 40, 470, 300], [2.2, 300, 40, 470, 300], [2.36, 520, 400, 620, 430], [2.56, 520, 400, 620, 430], [2.82, 600, 300, 640, 470], [2.96, 600, 300, 640, 470],
  [3.12, 330, 570, 470, 340], [3.22, 330, 570, 470, 340], [3.42, 350, 130, 860, 740], [3.96, 350, 130, 860, 740],
  [4.12, 880, 0, 430, 270], [4.2, 880, 0, 430, 270], [4.32, 330, 250, 640, 400], [4.46, 330, 250, 640, 400], [4.66, 230, 60, 1060, 960], [4.96, 290, 90, 940, 900],
  [5.14, 330, 40, 470, 300], [5.22, 330, 40, 470, 300], [5.38, 430, 300, 640, 400], [5.96, 430, 300, 640, 400],
  [6.14, 430, 40, 560, 470], [6.96, 430, 40, 560, 470],
  [7.12, 800, 0, 430, 270], [7.2, 800, 0, 430, 270], [7.34, 330, 220, 640, 460], [7.62, 330, 220, 640, 460], [7.84, -190, -110, 1680, 1120],
];
// [from, to, x, y, width, height]: what is bright while the rest is dark.
const SPOTS = [
  [1.05, 1.28, 245, 67, 128, 46], [2.05, 2.24, 414, 69, 42, 42], [3.05, 3.26, 404, 855, 234, 40], [4.05, 4.24, 1148, 8, 100, 45],
  [5.05, 5.25, 497, 69, 42, 42], [6.42, 6.62, 646, 69, 112, 42], [7.05, 7.24, 976, 8, 102, 45],
];
const CLICKS = [1.18, 2.17, 3.19, 4.17, 4.44, 5.18, 5.36, 6.54, 7.17, 7.6];
let pointerKeys, lineEnd, shiftPerEnter = 29;

let focus, unit, lastCanvas = '';

function measure() {
  const w = stage.clientWidth, h = stage.clientHeight;
  // Where the camera's part goes: beside the text, or below it on a narrow screen.
  focus = w > 900 ? { x: w * .4, y: 26, w: w * .58, h: h - 120 } : { x: 12, y: h * .33, w: w - 24, h: h * .67 - 82 };
  unit = (film.offsetHeight - h) / END;
}

/** How far the formula has been moved to its better place. */
const moved = p => move(p, 2.62, 2.8);

function renderInk(p, written) {
  const note = p < 5.06, times = [
    note ? written : 2, part(p, 1.32, 1.68), part(p, 1.68, 1.86), part(p, 1.87, 1.93), part(p, 2.36, 2.52), moved(p),
    part(p, 5.64, 5.88), part(p, 6.68, 6.86), note ? 1 - part(p, 4.98, 5.06) : 1 - part(p, 5.98, 6.04), part(p, 6.98, 7),
  ];
  const canvas = $('.ink'), key = times.join();
  if (key === lastCanvas) return renderInk.pen;
  lastCanvas = key;
  const ctx = canvas.getContext('2d');
  ctx.clearRect(0, 0, PAGE.w, PAGE.h);
  let pen = null;
  const line = (strokes, t, dx = 0, dy = 0) => {
    ctx.save();
    ctx.translate(dx, dy);
    const at = draw(ctx, strokes, t);
    ctx.restore();
    if (at) pen = [PAGE.x + at[0] + dx, PAGE.y + at[1] + dy];
  };
  if (note) {
    ctx.globalAlpha = times[8];
    line(ink.marker, times[3]);
    line(ink.title, times[0]);
    line(ink.drawing, times[1]);
    const away = 1 - times[5];
    line(ink.formula, times[2], FORMULA.dx * away, FORMULA.dy * away);
    if (times[4] > 0 && p < 2.6) { // the lasso
      const loop = lasso.slice(0, Math.max(2, Math.ceil(lasso.length * times[4])));
      ctx.globalAlpha = 1 - part(p, 2.54, 2.58);
      ctx.strokeStyle = '#2e6be6';
      ctx.lineWidth = 2.2;
      ctx.setLineDash([9, 7]);
      ctx.beginPath();
      loop.forEach(([x, y]) => ctx.lineTo(x, y));
      ctx.stroke();
      ctx.setLineDash([]);
    }
    ctx.globalAlpha = 1;
  } else if (p < 6.04) {
    ctx.globalAlpha = times[8];
    line(ink.answer, times[6]);
    ctx.globalAlpha = 1;
  } else line(ink.notes, times[7]);
  return renderInk.pen = pen;
}

const lasso = stroke(BLUE, 2, around(581 + FORMULA.dx, 298 + FORMULA.dy, 156, 68)).points;

function lassoAt(p) {
  const [x, y] = lasso[Math.floor((lasso.length - 1) * part(p, 2.36, 2.52))];
  return [PAGE.x + x, PAGE.y + y];
}

function renderLens(p) {
  const lens = $('.lens'), shown = during(p, 4.68, 4.97, .05);
  const [x, y] = curve(track([[4.7, .12], [4.93, .74]], p)[0]);
  put(lens, shown, `translate(${PAGE.x + x - 200}px,${PAGE.y + y - 200}px) scale(${mix(.5, 1, shown)})`);
  if (!shown) return;
  paintLens(lens, x, y);
}

function render(p, written) {
  // The camera. In the opening the window leans back and rises.
  const [x, y, w, h] = track(CAMERA, p), scale = Math.min(focus.w / w, focus.h / h);
  const lean = 1 - move(p, 0, .75), rise = 1 - ease(written);
  camera.style.transform = `translate(${focus.x + focus.w / 2 - (x + w / 2) * scale}px,${focus.y + focus.h / 2 - (y + h / 2) * scale + rise * 90}px) scale(${scale})`;
  const back = move(p, 4.48, 4.66) * (1 - move(p, 4.98, 5.1)); // the window steps back for the sheet
  const last = move(p, 7.68, 7.86);
  put(app, (1 - .72 * back) * clamp(written * 2.5), `perspective(2400px) translateZ(${-260 * back}px) rotateX(${lean * 13 + rise * 14}deg) rotateY(${lean * -17}deg)`);

  shots.forEach((shot, i) => {
    const [title, text] = i ? [during(p, i + .04, i + 1.02, .1), during(p, i + .08, i + 1.02, .1)] : [1 - move(p, .7, .95), 1 - move(p, .66, .9)];
    const stays = i === shots.length - 1 && p > i + .5; // the end keeps its links
    put(shot, stays ? 1 : Math.max(title, text));
    const leaving = p > i + .5 ? -1 : 1;
    [...shot.children].forEach((node, n) => {
      const seen = stays ? 1 : n ? text : title;
      node.style.opacity = seen;
      node.style.transform = `translateY(${(1 - seen) * 34 * leaving}px)`;
      node.style.filter = seen > .99 ? '' : `blur(${(1 - seen) * 9}px)`;
    });
  });

  // The window
  put(plates.lasso, move(p, 2.165, 2.175));
  ['music', 'dots', 'graph'].forEach((name, i) => {
    const t = move(p, 3.32 + i * .17, 3.5 + i * .17), node = plates[name];
    put(node, t && p < 5.1 ? 1 : 0);
    node.style.clipPath = t < 1 ? `circle(${t * 1080}px at 24% 100%)` : 'none'; // it spreads from the Paper button
  });
  const enters = [5.42, 5.47, 5.52, 5.57], down = enters.reduce((sum, at) => sum + move(p, at, at + .035), 0) * shiftPerEnter;
  put(plates.pdf, move(p, 5, 5.07));
  put(plates.questions, move(p, 5, 5.07), `translateY(${down}px)`);
  put(plates.word0, move(p, 6, 6.07));
  const picked = mix(451, 850, part(p, 6.2, 6.38));
  put(plates.word1, p > 6.2 ? 1 : 0);
  plates.word1.style.clipPath = p < 6.38 ? `inset(430px ${1300 - picked}px 420px 451px)` : 'none';
  put(plates.word2, move(p, 6.545, 6.56));

  const pen = renderInk(p, clamp((written - .45) / .55));
  const away = 1 - moved(p);
  $('.picked').style.width = FORMULA.w + 'px';
  $('.picked').style.height = FORMULA.h + 'px';
  put($('.picked'), during(p, 2.54, 2.97, .03), `translate(${PAGE.x + FORMULA.x + FORMULA.dx * away}px,${PAGE.y + FORMULA.y + FORMULA.dy * away}px)`);
  put($('.caret'), p > 5.365 && p < 5.66 && (down % shiftPerEnter || p * 40 % 1 < .7) ? 1 : 0, `translate(${lineEnd + (down ? 448 - lineEnd : 0)}px,${391 + down}px)`);

  // Dialogs
  const dialog = Math.max(during(p, 4.2, 4.5, .04), during(p, 7.2, 7.66, .04));
  put($('.veil'), dialog);
  for (const [name, from, to] of [['export', 4.2, 4.5], ['backup', 7.2, 7.66]]) {
    const t = during(p, from, to, .06);
    put(plates[name], t, `translateY(${(1 - t) * 26}px) scale(${mix(.93, 1, t)})`);
  }

  // What leaves the window
  const lift = move(p, 4.48, 4.68), gone = move(p, 4.95, 5.08);
  put($('.sheet'), part(p, 4.47, 4.5) * (1 - gone), `perspective(2600px) translateY(${lift * -12 - gone * 260}px) translateZ(${lift * 60}px) rotateX(${Math.sin(lift * Math.PI) * 16}deg) rotateZ(${lift * -1.6}deg)`);
  renderLens(p);
  ghosts.forEach((ghost, i) => put(ghost, last, `translate(${(i ? 1 : -1) * last * 150}px,${-last * 62}px) scale(${mix(1, .86, last)}) rotate(${(i ? 1 : -1) * last * 4}deg)`));

  const spot = SPOTS.find(([from, to]) => p > from && p < to);
  put($('.spot'), spot ? during(p, spot[0], spot[1], .05) : 0);
  if (spot) {
    const [, , sx, sy, sw, sh] = spot, r = 11;
    $('.spot').style.clipPath = `path(evenodd,"M0 0H1300V900H0ZM${sx + r} ${sy}h${sw - 2 * r}a${r} ${r} 0 0 1 ${r} ${r}v${sh - 2 * r}a${r} ${r} 0 0 1 ${-r} ${r}h${2 * r - sw}a${r} ${r} 0 0 1 ${-r} ${-r}v${2 * r - sh}a${r} ${r} 0 0 1 ${r} ${-r}Z")`;
  }

  // Pointer, pen and key. They keep their size on screen whatever the camera shows.
  const own = Math.min(1.3, .95 / scale), [px, py] = p > 2.36 && p < 2.52 ? lassoAt(p) : track(pointerKeys, p);
  const press = CLICKS.reduce((most, at) => Math.max(most, 1 - Math.abs(p - at) / .018), 0);
  const busy = [[1.08, 1.27], [2.08, 2.94], [3.08, 3.34], [4.08, 4.5], [5.08, 5.42], [6.1, 6.64], [7.08, 7.66]].find(([from, to]) => p > from && p < to);
  put($('.pointer'), busy ? during(p, busy[0], busy[1], .03) : 0, `translate(${px - 5 * own}px,${py - 3 * own}px) scale(${own * (1 - .2 * press)})`);
  put($('.nib'), pen ? 1 : 0, pen ? `translate(${pen[0]}px,${pen[1] - 64 * own}px) scale(${own})` : undefined);
  const key = enters.reduce((most, at) => Math.max(most, 1 - Math.abs(p - at) / .02), 0);
  put($('.enter'), during(p, 5.38, 5.65, .03), `translate(480px,${424 + down}px) scale(${own * (1 - .12 * key)}) translateY(${key * 4}px)`);
}
document.querySelectorAll('.pointer, .nib, .enter').forEach(node => { node.style.transformOrigin = '0 0'; });
$('.nib').style.transformOrigin = '0 100%';
$('.lens').style.transformOrigin = '50% 50%';

/* ---------- Time ---------- */

let shown = 0, opening = 0, current = -1, frame = 0, before = 0, playing = null;

const wanted = () => Math.min(END, Math.max(0, (scrollY - film.offsetTop + parseFloat(getComputedStyle(stage).top)) / unit));
const scrollToMoment = p => scrollTo({ top: film.offsetTop - parseFloat(getComputedStyle(stage).top) + p * unit, behavior: 'instant' });

function tick(now) {
  frame = 0;
  const dt = Math.min(50, now - before || 16);
  before = now;
  if (playing) {
    const t = Math.min(1, (playing.time += dt) / playing.length);
    scrollToMoment(mix(playing.from, playing.to, t < 1 ? t * t * (3 - 2 * t) * .5 + t * .5 : 1));
    if (t === 1) playing = null;
  }
  const target = wanted();
  if (calm.matches) { // each feature as one still picture
    const still = target < .6 ? 0 : Math.min(steps.length, Math.max(1, Math.floor(target))) + SETTLED;
    if (still !== shown) stage.animate({ opacity: [.2, 1] }, 200);
    shown = still;
    opening = 1;
  } else {
    shown += (target - shown) * (1 - Math.exp(-dt / 95)); // the camera has weight
    if (Math.abs(target - shown) < .0004) shown = target;
    opening = Math.min(1, opening + dt / 1900);
  }
  render(shown, opening);
  mark(shown < 1 ? -1 : Math.min(steps.length, Math.floor(shown)) - 1);
  if (playing || shown !== target && !calm.matches || opening < 1) wake();
}

function wake() {
  if (!frame) frame = requestAnimationFrame(tick);
}

function mark(index) {
  if (index === current) return;
  current = index;
  steps.forEach((button, i) => i === index ? button.setAttribute('aria-current', 'step') : button.removeAttribute('aria-current'));
  const url = new URL(location.href);
  url.hash = steps[index]?.dataset.step || '';
  history.replaceState(null, '', url);
}

/** Plays a feature from its start. A far one gets a cut, not a race through all between. */
async function play(index) {
  const from = index + 1.02, to = index + 1 + SETTLED;
  if (index < 0) { playing = null; cut(0); return; }
  if (index >= steps.length) return;
  if (calm.matches) { scrollToMoment(to); return; }
  const near = shown <= from + .02 && shown > from - 1.1;
  if (!near) await cut(from);
  playing = { from: near ? wanted() : from, to, time: 0, length: near ? 5200 : 4600 };
  wake();
}

async function cut(p) {
  const out = stage.animate({ opacity: [1, 0] }, { duration: calm.matches ? 0 : 160, fill: 'forwards' });
  await out.finished;
  scrollToMoment(p);
  shown = p;
  render(p, opening);
  out.cancel();
  stage.animate({ opacity: [0, 1] }, calm.matches ? 0 : 260);
  wake();
}

const step = by => play((playing ? Math.floor(playing.to) - 1 : current) + by);
steps.forEach((button, i) => button.addEventListener('click', () => play(i)));
$('.film-start').addEventListener('click', () => play(0));
$('.film-next').addEventListener('click', () => step(1));
for (const event of ['wheel', 'touchstart', 'pointerdown', 'keydown']) addEventListener(event, () => { playing = null; }, { passive: true, capture: true });
document.addEventListener('keydown', event => {
  if (event.target.closest('header, footer') || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
  if (event.key === 'ArrowRight') step(1);
  else if (event.key === 'ArrowLeft') step(-1);
  else if (event.key === 'Escape' && current >= 0) play(-1);
  else return;
  event.preventDefault();
});

function setLanguage() {
  const vi = document.documentElement.lang === 'vi';
  document.querySelectorAll('[data-plate]').forEach(img => {
    img.decode().catch(() => {}); // now, not when the film gets to it
  });
  lineEnd = vi ? 819 : 991;
  pointerKeys = [
    [1.08, 420, 260], [1.17, 270, 96], [1.3, 270, 96],
    [2.08, 600, 260], [2.16, 437, 94], [2.24, 437, 94], [2.36, lasso[0][0] + PAGE.x, lasso[0][1] + PAGE.y], [2.52, lasso[0][0] + PAGE.x, lasso[0][1] + PAGE.y], [2.6, PAGE.x + 581 + FORMULA.dx, PAGE.y + 298 + FORMULA.dy], [2.62, PAGE.x + 581 + FORMULA.dx, PAGE.y + 298 + FORMULA.dy], [2.8, PAGE.x + 581, PAGE.y + 298], [3, 1010, 560],
    [3.08, 760, 740], [3.18, vi ? 592 : 580, 876], [3.4, vi ? 592 : 580, 876],
    [4.08, 1020, 210], [4.16, 1198, 32], [4.24, 1198, 32], [4.4, 868, 578], [4.6, 868, 578],
    [5.08, 690, 260], [5.17, 520, 92], [5.23, 520, 92], [5.34, lineEnd, 404], [5.5, lineEnd, 404],
    [6.1, 560, 560], [6.19, 452, 462], [6.2, 452, 462], [6.38, 838, 466], [6.42, 838, 466], [6.52, 668, 92], [6.8, 668, 92],
    [7.08, 940, 220], [7.16, 1016, 32], [7.24, 1016, 32], [7.54, 866, 612], [7.8, 866, 612],
  ];
  prepareInk(vi);
  lastCanvas = '';
  renderSheet();
  wake();
}
const renderSheet = () => paintSheet($('.sheet canvas'), plates.graph);
plates.graph.addEventListener('load', renderSheet);

function layout() {
  const at = wanted();
  measure();
  scrollToMoment(at); // the same moment, also after turning a phone
  lastCanvas = '';
  sizeCanvas($('.ink'), PAGE.w, PAGE.h, stage.clientWidth > 900 ? 2.5 : 2);
  wake();
}

function openLink() {
  const index = steps.findIndex(button => button.dataset.step === location.hash.slice(1));
  if (index >= 0) { opening = 1; play(index); }
}

sizeCanvas($('.lens'), 400, 400, 2);
measure();
sizeCanvas($('.ink'), PAGE.w, PAGE.h, stage.clientWidth > 900 ? 2.5 : 2);
setLanguage();
let width = stage.clientWidth;
addEventListener('resize', () => { if (stage.clientWidth !== width || Math.abs((film.offsetHeight - stage.clientHeight) / END - unit) > 1) { width = stage.clientWidth; layout(); } });
addEventListener('scroll', wake, { passive: true });
addEventListener('hashchange', openLink);
document.addEventListener('languagechange', setLanguage);
history.scrollRestoration = 'manual';
openLink();
