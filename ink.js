'use strict';
// Ink that writes itself on pictures of the app, for the feature tour (tour.js) and the home page (home.js).
// Positions are pixels of the page in the 1300 x 900 app window of assets/tour.

const PAGE = { x: 358, y: 142, w: 816, h: 708 };
const clamp = x => Math.min(1, Math.max(0, x));
const ease = x => x < .5 ? 4 * x ** 3 : 1 - (2 - 2 * x) ** 3 / 2;
const mix = (a, b, t) => a + (b - a) * t;
const part = (p, from, to) => clamp((p - from) / (to - from));
const move = (p, from, to) => ease(part(p, from, to));
/** 0, then 1 between the two moments, then 0 again. */
const during = (p, from, to, fade = .05) => move(p, from, from + fade) * (1 - move(p, to - fade, to));

/* ---------- Ink ---------- */

// Letters as pen strokes. Height above the line is negative, 18 for a tall letter.
const LETTERS = {
  h: [9, [1,-18, .6,-9, .2,0, .8,-5, 3.5,-9, 6,-7.5, 6.3,-3, 6.8,-.2, 8.5,-1]],
  '=': [10, [0,-8, 4,-8.4, 8.5,-8.3], [0,-4, 4,-4.2, 8.5,-4.4]],
  v: [8, [0,-9, 1.6,-4, 3.2,0, 3.2,0, 5,-5, 7,-9.6]],
  0: [9, [4,-16, 1,-13, .4,-6, 2.6,-.2, 6,-3, 7,-10, 5.4,-15.4, 3.4,-16]],
  1: [6, [0,-12.5, 3,-16, 3,-16, 2.9,-8, 3,0]],
  2: [10, [.5,-13, 3,-16, 6.5,-14, 5.5,-9, .3,-.2, .3,-.2, 4,-.7, 8.2,-.2]],
  3: [9, [.6,-14.5, 3.5,-16, 6.3,-13.5, 3,-8.8, 3,-8.8, 6.6,-5.5, 4.4,-.4, 0,-1.6]],
  4: [10, [5,-16, 2.6,-11, .2,-5.6, .2,-5.6, 4,-5.8, 8.6,-6], [6.3,-10, 6.1,-4, 6,.6]],
  s: [7, [5.8,-8.4, 3,-10, .8,-7.8, 3.4,-5, 5.6,-2.4, 3.3,0, 0,-1.2]],
  i: [5, [1,-9, 1,-3, 2.4,0, 4,-1], [1.2,-13, 1.5,-12.4]],
  n: [9, [.5,-9, .8,-4, .8,0, .8,0, 1.6,-5, 4.5,-9, 6.4,-7, 6.6,-1, 8.4,-.8]],
  'α': [11, [9,-9, 6,-2.5, 3,0, .3,-3, 1.5,-8, 4.5,-9, 7,-3, 9.6,-.2]],
  '/': [9, [7,-18, 3.5,-7, 0,3]],
  g: [9, [6.5,-8, 3,-9.5, .3,-5, 2.5,-.5, 6,-3, 6.8,-9, 6.8,-9, 6.7,2, 3.5,7, 0,4.4]],
  t: [8, [3,-15, 2.6,-8, 2.7,-2, 4.5,-.2, 6.5,-1.4], [0,-10, 3,-10.4, 6.6,-10.5]],
  x: [9, [0,-9, 3.4,-4.6, 7,0], [7,-9.2, 3.4,-4.4, 0,.2]],
  y: [9, [0,-9, 1.4,-4, 3.6,-1.8], [7.4,-9.5, 4.6,-1.6, 2.4,4, 0,7]],
  '(': [6, [4,-19, .9,-11, 1,-2, 4,4]],
  ')': [6, [.4,-19, 3.6,-12, 3.6,-3, .4,4]],
};

/** A pen stroke through the points, with the pressure of a hand. */
function stroke(color, width, flat, even = false) {
  const n = flat.length / 2, points = [];
  const at = i => { const k = Math.min(n - 1, Math.max(0, i)) * 2; return [flat[k], flat[k + 1]]; };
  for (let i = 0; i < n - 1; i++) {
    const [a, b, c, d] = [at(i - 1), at(i), at(i + 1), at(i + 2)];
    const count = Math.max(2, Math.ceil(Math.hypot(c[0] - b[0], c[1] - b[1]) / 4));
    for (let k = i ? 1 : 0; k <= count; k++) {
      const t = k / count;
      points.push([0, 1].map(j => b[j] + .5 * t * (c[j] - a[j] + t * (2 * a[j] - 5 * b[j] + 4 * c[j] - d[j] + t * (3 * (b[j] - c[j]) + d[j] - a[j])))));
    }
  }
  let length = 0;
  points.forEach((point, i) => {
    if (i) length += Math.hypot(point[0] - points[i - 1][0], point[1] - points[i - 1][1]);
    point.push(length);
  });
  for (const point of points) {
    const u = point[2] / (length || 1);
    point.push(even ? width : width * (.5 + .62 * Math.sin(Math.PI * Math.min(1, .12 + u * .86)) ** .7 - .1 * u));
  }
  return { color, points, length };
}

/** Handwriting at a place on the page. `^` lifts the next letter, `_` lowers it, both make it small. */
function write(text, x, y, size, color, width = 2.6) {
  const out = [];
  let shift = 0, small = 1;
  for (const char of text) {
    if (char === '^' || char === '_') { small = .6; shift = char === '^' ? -9 : 5; continue; }
    if (char === ' ') { x += 5 * size; continue; }
    if (char === '√') { // its roof goes over the letters up to the next space
      const roof = text.slice(text.indexOf('√') + 1).startsWith('(') ? 66 : 12;
      out.push(stroke(color, width, [0,-6, 2,-7.6, 5,0, 5,0, 8,-22, 8,-22, 8 + roof / 2,-22.4, 9 + roof,-22].map((v, i) => i % 2 ? y + v * size : x + v * size)));
      text = text.replace('√', ' ');
      x += 9.5 * size;
      continue;
    }
    const [advance, ...lines] = LETTERS[char];
    const k = size * small;
    for (const line of lines) out.push(stroke(color, width * (small < 1 ? .85 : 1), line.map((v, i) => i % 2 ? y + shift * size + v * k : x + v * k)));
    x += (advance + 1.2) * k;
    shift = 0; small = 1;
  }
  return out;
}

const INK = '#1b2b4b', BLUE = '#2563eb', RED = '#dc3f45', PURPLE = '#8650ea';
const curve = u => [130 + 500 * u, 640 - 252 * 4 * u * (1 - u)]; // the flight of the ball, on the page
const around = (x, y, rx, ry) => Array.from({ length: 15 }, (_, i) => {
  const a = -2 + i / 13 * 2 * Math.PI;
  return [x + rx * Math.cos(a) * (1 + i / 400), y + ry * Math.sin(a) * (1 + i / 300)];
}).flat();
const FORMULA = { x: 446, y: 250, w: 270, h: 96, dx: -196, dy: 214 }; // on the page, and where it was first
let ink; // the drawings that depend on the language too

function prepareInk(vi) {
  const title = vi ? 392 : 312, line = vi ? 384 : 298;
  ink = {
    title: [stroke(BLUE, 4.6, [108,149, 108 + title * .12,153, 108 + title * .37,146, 108 + title * .62,152, 108 + title * .8,147])],
    drawing: [
      stroke(INK, 3, [130,640, 130,470, 130,300]), stroke(INK, 3, [121,313, 130,299, 130,299, 139,313]),
      stroke(INK, 3, [130,640, 420,641, 720,640]), stroke(INK, 3, [707,631, 721,640, 721,640, 707,649]),
      ...write('y', 92, 322, 1.35, INK), ...write('x', 700, 676, 1.35, INK),
      stroke(RED, 5, Array.from({ length: 21 }, (_, i) => curve(i / 20)).flat()),
      stroke(BLUE, 3.6, [130,640, 168,571, 206,502]), stroke(BLUE, 3.6, [192,511, 207,500, 207,500, 208,518]),
      ...write('v_0', 142, 540, 1.35, BLUE),
      stroke('#8ea2bb', 3, [380,389, 380,515, 380,640]), ...write('h', 394, 606, 1.35, '#64789a'),
    ],
    formula: [...write('h = v_0^2 sin^2α / 2g', 472, 308, 1.48, INK, 2.9), stroke(PURPLE, 3.4, around(581, 298, 126, 41))],
    marker: [stroke('#f5b83d66', 34, [102,211, 102 + line * .5,209, 102 + line,211], true)],
    answer: [...write('t = √(2h / g) = √4 = 2 s', 116, 340, 1.5, BLUE, 3)],
    notes: vi ? [stroke(RED, 3.2, around(439, 319, 35, 18)), ...write('3x', 490, 330, 1.5, RED, 3)]
      : [stroke(RED, 3.2, around(434, 319, 58, 18)), ...write('3x', 508, 330, 1.5, RED, 3)],
  };
}

/** Draws the first part of the strokes. Returns where the pen is while it still writes. */
function draw(ctx, strokes, progress) {
  if (progress <= 0) return null;
  const pause = 26; // the way to the next stroke, as a length
  let left = progress * strokes.reduce((sum, s) => sum + s.length + pause, 0), pen = null;
  for (const { color, points, length } of strokes) {
    if (left <= 0) break;
    ctx.strokeStyle = color;
    ctx.lineCap = ctx.lineJoin = 'round';
    if (color.length > 7) { // the highlighter is see-through: one path, or the joints show
      ctx.lineCap = 'butt';
      ctx.lineWidth = points[0][3];
      ctx.beginPath();
      for (const [x, y, at] of points) if (at <= left) ctx.lineTo(x, y);
      ctx.stroke();
    } else for (let i = 1; i < points.length && points[i - 1][2] < left; i++) {
      const [a, b] = [points[i - 1], points[i]], t = Math.min(1, (left - a[2]) / (b[2] - a[2] || 1));
      ctx.lineWidth = b[3];
      ctx.beginPath();
      ctx.moveTo(a[0], a[1]);
      ctx.lineTo(mix(a[0], b[0], t), mix(a[1], b[1], t));
      ctx.stroke();
    }
    pen = points.find(point => point[2] >= left) || points[points.length - 1];
    left -= length + pause;
  }
  return progress < 1 ? pen : null;
}

/** Shows an element at a place. What cannot be seen costs nothing. */
function put(node, opacity, transform) {
  node.style.visibility = opacity > .002 ? 'visible' : 'hidden';
  if (opacity <= .002) return;
  node.style.opacity = opacity;
  if (transform !== undefined) node.style.transform = transform;
}

function sizeCanvas(canvas, w, h, scale) {
  canvas.width = w * scale;
  canvas.height = h * scale;
  canvas.getContext('2d').scale(scale, scale);
}

/** The page as it is exported: graph paper with the whole note. */
function paintSheet(canvas, graph) {
  sizeCanvas(canvas, 816, 1056, 2);
  const ctx = canvas.getContext('2d');
  if (graph.naturalWidth) {
    ctx.drawImage(graph, 0, 0, 816, 708);
    ctx.drawImage(graph, 0, 704, 1632, 704, 0, 704, 816, 352); // squares without anything on them
  }
  paintNote(ctx);
}

function paintNote(ctx) {
  for (const part of ['marker', 'title', 'drawing', 'formula']) draw(ctx, ink[part], 1);
}

/** The exported page around x, y through a magnifier. */
function paintLens(canvas, x, y, zoom = 5) {
  const ctx = canvas.getContext('2d');
  ctx.save();
  ctx.clearRect(0, 0, 400, 400);
  ctx.translate(200 - x * zoom, 200 - y * zoom);
  ctx.scale(zoom, zoom);
  ctx.strokeStyle = '#d3e0f5';
  ctx.lineWidth = .9;
  ctx.beginPath();
  for (let i = 1; i < 26; i++) { ctx.moveTo(i * 32, 0); ctx.lineTo(i * 32, 1056); }
  for (let i = 1; i < 33; i++) { ctx.moveTo(0, i * 32); ctx.lineTo(816, i * 32); }
  ctx.stroke();
  paintNote(ctx);
  ctx.restore();
}
