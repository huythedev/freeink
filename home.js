'use strict';
// The home page: the app window at the top and one small scene in each feature card.
// `render(t)` draws any moment of a scene, 0 to 1, from the layers of assets/tour and the ink of ink.js.

const calm = matchMedia('(prefers-reduced-motion: reduce)');
const paper = 'left:358px;top:142px;width:816px;height:708px';
const plate = (name, style = '', kind = '') => `<img data-plate="${name}" class="plate ${kind}" alt="" decoding="async" style="${style}">`;
const INK_LAYER = '<canvas class="ink"></canvas><img class="nib" src="assets/pen.svg" alt="">';
const DIALOG = plate('backup', 'left:366px;top:253.5px;width:568px;height:393.5px', 'dialog');

/** Draws the lines of a list of [strokes, from, to], and the pen where it writes. */
function writeInk(scene, t, lines) {
  const canvas = scene.find('.ink'), ctx = canvas.getContext('2d');
  ctx.clearRect(0, 0, PAGE.w, PAGE.h);
  let pen = null;
  for (const [strokes, from, to] of lines) pen = draw(ctx, strokes, part(t, from, to)) || pen;
  const own = Math.min(1.7, .8 / scene.scale);
  put(scene.find('.nib'), pen ? 1 : 0, pen ? `translate(${PAGE.x + pen[0]}px,${PAGE.y + pen[1] - 64}px) scale(${own})` : undefined);
}

// view: the part of the window that must be seen, as x, y, width, height.
const SCENES = {
  hero: {
    view: [0, 0, 1300, 900], time: 6500, html: INK_LAYER,
    render(scene, t) {
      writeInk(scene, t, [[ink.marker, .11, .17], [ink.title, .02, .1], [ink.drawing, .19, .68], [ink.formula, .7, 1]]);
    },
  },
  ink: {
    view: [440, 236, 650, 260], time: 4200, html: plate('pen') + INK_LAYER,
    render(scene, t) {
      writeInk(scene, t, [[ink.marker, .2, .32], [ink.title, 0, .17], [ink.formula, .36, 1]]);
    },
  },
  pages: {
    view: [365, 560, 420, 330], time: 2600,
    html: plate('pen') + ['music', 'dots', 'graph'].map(name => plate(name, paper, 'paper')).join(''),
    render(scene, t) {
      ['music', 'dots', 'graph'].forEach((name, i) => {
        const open = move(t, .04 + i * .2, .56 + i * .2), node = scene.find(`[data-plate=${name}]`);
        put(node, open ? 1 : 0);
        node.style.clipPath = `circle(${open * [345, 245, 145][i]}px at 24% 100%)`; // it spreads from the Paper button
      });
    },
  },
  pdf: {
    view: [405, 330, 690, 350], time: 4200,
    html: plate('pdf') + plate('questions', 'left:382px;top:440px;width:800px;height:180px') + INK_LAYER + '<kbd class="enter">Enter ↵</kbd>',
    render(scene, t) {
      const enters = [.1, .19, .28, .37];
      const down = enters.reduce((sum, at) => sum + move(t, at, at + .06), 0) * 29;
      const key = enters.reduce((most, at) => Math.max(most, 1 - Math.abs(t - at) / .035), 0);
      put(scene.find('[data-plate=questions]'), 1, `translateY(${down}px)`);
      put(scene.find('.enter'), during(t, .01, .52, .05), `translate(480px,${424 + down}px) scale(${1.15 - .12 * key})`);
      writeInk(scene, t, [[ink.answer, .54, 1]]);
    },
  },
  word: {
    view: [405, 300, 640, 250], time: 3800,
    html: plate('word0') + plate('word1') + plate('word2') + INK_LAYER,
    render(scene, t) {
      const picked = mix(451, 850, part(t, .06, .34));
      put(scene.find('[data-plate=word1]'), t > .06 ? 1 : 0);
      scene.find('[data-plate=word1]').style.clipPath = t < .34 ? `inset(430px ${1300 - picked}px 420px 451px)` : 'none';
      put(scene.find('[data-plate=word2]'), move(t, .46, .5));
      writeInk(scene, t, [[ink.notes, .6, 1]]);
    },
  },
  backup: {
    view: [326, 200, 648, 480], time: 1700, html: DIALOG + DIALOG + DIALOG,
    render(scene, t) {
      const out = move(t, .25, 1);
      scene.all('.dialog').forEach((copy, i) => {
        const side = [-1, 1, 0][i];
        put(copy, side ? out : 1, `translate(${side * out * 46}px,${side * out * -34}px) rotate(${side * out * 5}deg) scale(${mix(.9, 1, move(t, 0, .5))})`);
      });
    },
  },
  export: {
    view: [440, 330, 690, 430], time: 4600,
    html: plate('graph', 'display:none') + '<div class="sheet"><canvas></canvas></div><canvas class="lens"></canvas>',
    setup(scene) {
      sizeCanvas(scene.find('.lens'), 400, 400, 2);
      const graph = scene.find('[data-plate=graph]');
      graph.decode().then(() => { paintSheet(scene.find('.sheet canvas'), graph); }, () => {});
      paintSheet(scene.find('.sheet canvas'), graph);
    },
    render(scene, t) {
      const flat = move(t, 0, .3), [x, y] = curve(mix(.1, .76, move(t, .3, 1))), lens = scene.find('.lens');
      put(scene.find('.sheet'), 1, `perspective(2600px) translateY(${(1 - flat) * 150}px) rotateX(${(1 - flat) * 38}deg) rotateZ(${mix(-7, -1.6, flat)}deg)`);
      put(lens, move(t, .24, .4), `translate(${PAGE.x + x - 200}px,${PAGE.y + y - 200}px) scale(${mix(.3, .66, move(t, .24, .4))})`);
      paintLens(lens, x, y);
    },
  },
};

const scenes = [...document.querySelectorAll('[data-scene]')].map(box => {
  const kind = SCENES[box.dataset.scene], window = box.querySelector('.view');
  window.insertAdjacentHTML('beforeend', kind.html);
  const canvas = window.querySelector('.ink');
  if (canvas) sizeCanvas(canvas, PAGE.w, PAGE.h, 2);
  return { ...kind, box, window, shown: 0, start: 0, playing: false, find: selector => window.querySelector(selector), all: selector => window.querySelectorAll(selector) };
});

function frame(scene, now) {
  scene.start ||= now;
  scene.shown = clamp((now - scene.start) / scene.time);
  scene.render(scene, scene.shown);
  scene.playing = scene.shown < 1;
  if (scene.playing) requestAnimationFrame(time => frame(scene, time));
}

function play(scene) {
  if (scene.playing || calm.matches) return;
  scene.playing = true;
  scene.start = 0;
  requestAnimationFrame(now => frame(scene, now));
}

function fit(scene) {
  const [x, y, w, h] = scene.view, { clientWidth, clientHeight } = scene.box;
  scene.scale = Math.min(clientWidth / w, clientHeight / h);
  scene.window.style.transform = `translate(${clientWidth / 2 - (x + w / 2) * scene.scale}px,${clientHeight / 2 - (y + h / 2) * scene.scale}px) scale(${scene.scale})`;
  if (!scene.playing) scene.render(scene, scene.shown);
}

function setLanguage() {
  prepareInk(document.documentElement.lang === 'vi');
  for (const scene of scenes) {
    scene.setup?.(scene);
    fit(scene);
  }
}

const inView = new IntersectionObserver(entries => entries.forEach(entry => {
  if (!entry.isIntersecting) return;
  inView.unobserve(entry.target);
  play(scenes.find(scene => scene.box === entry.target));
}), { threshold: .6 });
const resized = new ResizeObserver(entries => entries.forEach(entry => fit(scenes.find(scene => scene.box === entry.target))));
for (const scene of scenes) {
  if (calm.matches) scene.shown = 1;
  inView.observe(scene.box);
  resized.observe(scene.box);
  scene.box.closest('a').addEventListener('pointerenter', event => { if (event.pointerType === 'mouse' && scene.shown === 1) play(scene); });
}
document.addEventListener('languagechange', setLanguage);
loadPlates();
setLanguage();
