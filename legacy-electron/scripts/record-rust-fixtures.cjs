'use strict';
// Deterministic golden fixture recorder inspired by erkamyaman/rust-anything.
// Captures reference behavior of FreeInk's pure JS modules into JSONL files
// so Rust crates can replay and gate every function for 1:1 parity.
const fs = require('node:fs');
const path = require('node:path');

const Ink = require('../ink-engine.js');
const Runtime = require('../runtime.js');
const Images = require('../image-tools.js');
const Colors = require('../color-picker.js');

const outDir = path.resolve(__dirname, '../../freeink-rs/fixtures');
fs.mkdirSync(outDir, { recursive: true });

function writeJsonl(name, records) {
  const file = path.join(outDir, name);
  const content = records.map((r) => JSON.stringify(r)).join('\n') + '\n';
  fs.writeFileSync(file, content, 'utf8');
  console.log(`Wrote ${records.length} cases -> ${path.relative(process.cwd(), file)}`);
}

// ---------------------------------------------------------------------------
// 1. ink-engine.jsonl
// ---------------------------------------------------------------------------
const inkCases = [];
const round = (n) => (Number.isFinite(n) ? Number(n.toFixed(6)) : n);
const roundPt = (p) => {
  const out = { x: round(p.x), y: round(p.y) };
  if (p.p !== undefined) out.p = round(p.p);
  if (p.tx !== undefined) out.tx = round(p.tx);
  if (p.ty !== undefined) out.ty = round(p.ty);
  if (p.t !== undefined) out.t = round(p.t);
  return out;
};

// widthAt cases
const widthSpecs = [
  { tool: 'pen', width: 40, p: 0.5, tx: 0, ty: 0 },
  { tool: 'pen', width: 10, p: 0.03, tx: 0, ty: 0 },
  { tool: 'pen', width: 10, p: 0.25, tx: 0, ty: 0 },
  { tool: 'pen', width: 10, p: 0.5, tx: 0, ty: 0 },
  { tool: 'pen', width: 10, p: 0.75, tx: 0, ty: 0 },
  { tool: 'pen', width: 10, p: 1.0, tx: 0, ty: 0 },
  { tool: 'pencil', width: 8, p: 0.5, tx: 0, ty: 0 },
  { tool: 'pencil', width: 8, p: 0.8, tx: 0, ty: 0 },
  { tool: 'pencil', width: 8, p: 0.2, tx: 0, ty: 0 },
  { tool: 'highlighter', width: 6, p: 0.9, tx: 30, ty: 45 },
];
for (const spec of widthSpecs) {
  const pts = [{ x: 10, y: 10, p: spec.p, tx: spec.tx, ty: spec.ty }];
  inkCases.push({
    fn: 'widthAt',
    input: { points: pts, index: 0, stroke: { tool: spec.tool, width: spec.width } },
    expected: round(Ink.widthAt(pts, 0, { tool: spec.tool, width: spec.width })),
  });
}
const tiltedPts = [
  { x: 10, y: 10, p: 0.1, tx: 0, ty: 75 },
  { x: 15, y: 10, p: 0.4, tx: 0, ty: 75 },
  { x: 20, y: 10, p: 0.9, tx: 0, ty: 75 },
];
inkCases.push({
  fn: 'widthAt',
  input: { points: tiltedPts, index: 1, stroke: { tool: 'pen', width: 5 } },
  expected: round(Ink.widthAt(tiltedPts, 1, { tool: 'pen', width: 5 })),
});

// visibleSamples cases
const timedPts = [
  { x: 10, y: 10, p: 0.1, tx: 0, ty: 0, t: 0 },
  { x: 15, y: 10, p: 0.4, tx: 0, ty: 0, t: 10 },
  { x: 20, y: 10, p: 0.9, tx: 0, ty: 0, t: 20 },
  { x: 26, y: 10, p: 0.8, tx: 0, ty: 0, t: 40 },
];
for (const [now, delay] of [[30, 24], [70, 24], [30, 0], [5, 24]]) {
  inkCases.push({
    fn: 'visibleSamples',
    input: { points: timedPts, now, delay },
    expected: Ink.visibleSamples(timedPts, now, delay).map(roundPt),
  });
}

// smoothPoints cases
const stairs = [];
for (let i = 0; i < 20; i++) {
  stairs.push({ x: 10 + i, y: 10 + i, p: 0.5 }, { x: 11 + i, y: 10 + i, p: 0.5 });
}
const wobbly = [];
for (let i = 0; i <= 40; i++) {
  wobbly.push({ x: 20 + i * 1.5, y: 100 + Math.sin(i * 1.7) * 1.5, p: 0.5, t: i * 8 });
}
const vStroke = [
  { x: 20, y: 20, p: 0.5 },
  { x: 40, y: 50, p: 0.5 },
  { x: 60, y: 80, p: 0.5 },
  { x: 80, y: 50, p: 0.5 },
  { x: 100, y: 20, p: 0.5 },
];
for (const [label, pts, level] of [
  ['stairs-natural', stairs, 'natural'],
  ['wobbly-natural', wobbly, 'natural'],
  ['v-corner-natural', vStroke, 'natural'],
  ['v-corner-off', vStroke, 'off'],
  ['wobbly-smooth', wobbly, 'smooth'],
]) {
  inkCases.push({
    fn: 'smoothPoints',
    id: label,
    input: { points: pts.map(roundPt), level },
    expected: Ink.smoothPoints(pts, level).map(roundPt),
  });
}

// outline cases
const arc = [];
for (let i = 0; i <= 4; i++) {
  const a = (Math.PI / 2) * (i / 4);
  arc.push({ x: 100 + Math.cos(a) * 80, y: 100 + Math.sin(a) * 80, p: 0.5 });
}
const slow = [];
for (let i = 0; i < 45; i++) {
  slow.push({ x: 50 + i * 0.075, y: 82 + Math.sin(i * 0.37) * 0.18, p: 0.3 + (i % 4) * 0.14, tx: 15, ty: 25, t: i * 11 });
}
slow.push({ x: 53.3, y: 82.2, p: 0.8, t: 502 }, { x: 53.3, y: 82.2, p: 0.2, t: 513 }, { x: 53.0, y: 81.9, p: 0.8, t: 530 });
const stationary = [
  { x: 50, y: 82, p: 0.2 },
  { x: 50, y: 82, p: 0.9 },
  { x: 50, y: 82, p: 0.1 },
];
const twoPt = [{ x: 50, y: 100, p: 0.5 }, { x: 300, y: 100, p: 0.5 }];

for (const [id, pts, stroke] of [
  ['arc-natural', arc, { tool: 'pen', width: 4, smoothing: 'natural' }],
  ['arc-off', arc, { tool: 'pen', width: 4, smoothing: 'off' }],
  ['arc-smooth', arc, { tool: 'pen', width: 4, smoothing: 'smooth' }],
  ['two-pt-straight', twoPt, { tool: 'pen', width: 40, smoothing: 'natural' }],
  ['slow-handwriting', slow, { tool: 'pen', width: 5, smoothing: 'natural' }],
  ['stationary-dot', stationary, { tool: 'pen', width: 5, smoothing: 'natural' }],
  ['v-corner', vStroke, { tool: 'pen', width: 5, smoothing: 'natural' }],
  ['highlighter-arc', arc, { tool: 'highlighter', width: 6, smoothing: 'natural' }],
]) {
  const o = Ink.outline(pts, stroke);
  inkCases.push({
    fn: 'outline',
    id,
    input: { points: pts.map(roundPt), stroke },
    expected: {
      pointCount: o.points.length,
      ribbonCount: o.ribbons.length,
      first: { x: round(o.points[0].x), y: round(o.points[0].y), r: round(o.radii[0]) },
      last: { x: round(o.points.at(-1).x), y: round(o.points.at(-1).y), r: round(o.radii.at(-1)) },
      points: o.points.map((pt, i) => ({ x: round(pt.x), y: round(pt.y), r: round(o.radii[i]) })),
    },
  });
}

// Large stress outlines (summary only to keep fixtures compact)
const dense = Array.from({ length: 10000 }, (_, i) => ({ x: 50 + (10 * i) / 9999, y: 82 + Math.sin(i * 0.3) * 0.05, p: 0.5 }));
const denseO = Ink.outline(dense, { tool: 'pen', width: 5, smoothing: 'natural' });
inkCases.push({
  fn: 'outline_summary',
  id: 'dense-10k',
  input: { count: dense.length, stroke: { tool: 'pen', width: 5, smoothing: 'natural' } },
  expected: { pointCount: denseO.points.length, ribbonCount: denseO.ribbons.length, maxPoints: 50 },
});
writeJsonl('ink-engine.jsonl', inkCases);

// ---------------------------------------------------------------------------
// 2. runtime.jsonl
// ---------------------------------------------------------------------------
const runtimeCases = [];
for (const [input, total] of [
  ['1-3, 5, 2', 6],
  ['4', 4],
  ['2-4, 4-5', 5],
  ['', 4],
  ['5-2', 6],
  ['1, 9', 6],
  ['abc', 6],
]) {
  try {
    runtimeCases.push({ fn: 'parsePageRange', input: { input, total }, expected: { ok: Runtime.parsePageRange(input, total) } });
  } catch (e) {
    runtimeCases.push({ fn: 'parsePageRange', input: { input, total }, expected: { err: e.message } });
  }
}
for (const [w, h] of [[800, 600], [10000, 10000], [12000, 1000], [4096, 100]]) {
  runtimeCases.push({ fn: 'fittedImage', input: { w, h }, expected: Runtime.fittedImage(w, h) });
}
for (const args of [
  { count: 200, scrollTop: 0, height: 800, pageHeight: 1056 },
  { count: 200, scrollTop: 50 * 1082, height: 800, pageHeight: 1056 },
  { count: 200, scrollTop: 199 * 1082, height: 800, pageHeight: 1056 },
  { count: 0, scrollTop: 0, height: 800, pageHeight: 1056 },
]) {
  runtimeCases.push({ fn: 'pageWindow', input: args, expected: Runtime.pageWindow(args) });
}
const strokeItem = { kind: 'stroke', width: 3, tool: 'pen', points: [{ x: 10, y: 20 }, { x: 110, y: 80 }] };
const hlItem = { kind: 'stroke', width: 6, tool: 'highlighter', points: [{ x: 50, y: 50 }, { x: 200, y: 120 }] };
runtimeCases.push({ fn: 'strokeBounds', input: strokeItem, expected: Runtime.strokeBounds(strokeItem) });
runtimeCases.push({ fn: 'strokeBounds', input: hlItem, expected: Runtime.strokeBounds(hlItem) });

const mask = { width: 20, points: [{ x: 20, y: 50 }, { x: 40, y: 50 }] };
const eraseSrc = [
  { id: 'ink', kind: 'stroke', width: 3, tool: 'pen', points: [{ x: 0, y: 50 }, { x: 100, y: 50 }] },
  { id: 'far', kind: 'image', x: 0, y: 500, w: 10, h: 10 },
];
const eraseRes = Runtime.eraseItems(eraseSrc, mask, (it) => (it.kind === 'stroke' ? Runtime.strokeBounds(it) : it));
runtimeCases.push({
  fn: 'eraseItems',
  input: { items: eraseSrc, mask },
  expected: { changed: eraseRes.changed, maskedIndices: eraseRes.items.map((it, i) => (it.erasures?.length ? i : -1)).filter((i) => i >= 0) },
});

const validNotePayload = {
  note: {
    title: 'Sample',
    pages: [{
      template: 'ruled',
      items: [
        { kind: 'stroke', inkVersion: 2, tool: 'pen', color: '#1260a5', width: 3, smoothing: 'smooth', points: [{ x: 10, y: 20, p: 0.5 }], erasures: [mask] },
        { kind: 'shape', shape: 'ellipse', x: 10, y: 10, x2: 100, y2: 60, width: 2, color: '#db464c' },
        { kind: 'text', text: 'Xin chào', x: 20, y: 30, w: 400, size: 22, weight: 600, color: '#262e3a' },
      ],
    }],
  },
};
const backupPayload = {
  kind: 'library-backup',
  notes: [
    { title: 'A', pages: [{ template: 'blank', items: [] }] },
    { title: 'B', pages: [{ template: 'dots', items: [] }] },
  ],
};
for (const [id, payload] of [
  ['valid-note', validNotePayload],
  ['valid-backup', backupPayload],
  ['invalid-image-url', { pages: [{ items: [{ kind: 'image', src: 'https://example.com/a.png', x: 0, y: 0, w: 10, h: 10 }] }] }],
  ['invalid-infinity', { pages: [{ items: [{ kind: 'stroke', points: [{ x: null, y: 0 }] }] }] }],
  ['empty-backup', { kind: 'library-backup', notes: [] }],
]) {
  try {
    const out = Runtime.validateBackup(payload);
    runtimeCases.push({ fn: 'validateBackup', id, input: payload, expected: { ok: { kind: out.kind, noteCount: out.kind === 'library-backup' ? out.notes.length : 1 } } });
  } catch (e) {
    runtimeCases.push({ fn: 'validateBackup', id, input: payload, expected: { err: e.message } });
  }
}
writeJsonl('runtime.jsonl', runtimeCases);

// ---------------------------------------------------------------------------
// 3. image-tools.jsonl
// ---------------------------------------------------------------------------
const imageCases = [];
const baseBox = { x: 100, y: 200, w: 200, h: 100 };
imageCases.push({ fn: 'moveBox', input: { box: baseBox, dx: 50, dy: -30 }, expected: Images.moveBox(baseBox, 50, -30) });
imageCases.push({ fn: 'moveBox', input: { box: baseBox, dx: 900, dy: 900 }, expected: Images.moveBox(baseBox, 900, 900) });
for (const handle of ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w']) {
  for (const keepAspect of [false, true]) {
    const res = Images.resizeBox(baseBox, handle, 25, -15, { keepAspect });
    imageCases.push({
      fn: 'resizeBox',
      input: { box: baseBox, handle, dx: 25, dy: -15, keepAspect },
      expected: { x: round(res.x), y: round(res.y), w: round(res.w), h: round(res.h) },
    });
  }
}
const placed = Images.placeImage({ w: 1200, h: 800 }, { x: 0, y: 0, w: 816, h: 1056 }, { offset: 18 });
imageCases.push({ fn: 'placeImage', input: { size: { w: 1200, h: 800 }, view: { x: 0, y: 0, w: 816, h: 1056 }, offset: 18 }, expected: { x: round(placed.x), y: round(placed.y), w: round(placed.w), h: round(placed.h) } });
const restored = Images.restoreProportions({ x: 100, y: 100, w: 200, h: 400 }, 0.5);
imageCases.push({ fn: 'restoreProportions', input: { box: { x: 100, y: 100, w: 200, h: 400 }, ratio: 0.5 }, expected: { x: round(restored.x), y: round(restored.y), w: round(restored.w), h: round(restored.h) } });
const maskedItem = { x: 100, y: 200, w: 200, h: 100, erasures: [{ width: 20, points: [{ x: 150, y: 250 }] }] };
const transformed = Images.transformImage(structuredClone(maskedItem), { x: 200, y: 400, w: 400, h: 50 });
imageCases.push({
  fn: 'transformImage',
  input: { item: maskedItem, box: { x: 200, y: 400, w: 400, h: 50 } },
  expected: {
    x: round(transformed.x), y: round(transformed.y), w: round(transformed.w), h: round(transformed.h),
    maskWidth: round(transformed.erasures[0].width),
    maskAspect: round(transformed.erasures[0].aspect),
    maskPt: roundPt(transformed.erasures[0].points[0]),
  },
});
writeJsonl('image-tools.jsonl', imageCases);

// ---------------------------------------------------------------------------
// 4. color-picker.jsonl
// ---------------------------------------------------------------------------
const colorCases = [];
for (const raw of ['#fff', '#AbC', ' 262e3a ', '#397CDA', '#12', 'nope', '']) {
  colorCases.push({ fn: 'normalizeHex', input: raw, expected: Colors.normalizeHex(raw) });
}
for (const [h, s, v] of [[0, 1, 1], [120, 1, 1], [240, 1, 1], [215, 0.74, 0.85], [360, 0, 0], [30, 0.5, 0.8]]) {
  colorCases.push({ fn: 'hsvToHex', input: { h, s, v }, expected: Colors.hsvToHex(h, s, v) });
}
for (const hex of ['#262e3a', '#db464c', '#f0a829', '#49b976', '#397cda', '#ffffff', '#000000']) {
  const hsv = Colors.hexToHsv(hex, 42);
  colorCases.push({
    fn: 'hexToHsv',
    input: { hex, previousHue: 42 },
    expected: { h: round(hsv.h), s: round(hsv.s), v: round(hsv.v) },
  });
}
writeJsonl('color-picker.jsonl', colorCases);
