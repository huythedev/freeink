/* The charts of performance.html. Every number comes from performance.json, which bench/run.mjs in
   the main branch writes; a new version in that file shows up everywhere by itself. */
(async () => {
'use strict';
const vi = () => document.documentElement.lang === 'vi';
const say = (en, viet) => vi() ? viet : en;
const make = (tag, props = {}, ...children) => {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children);
  return node;
};
const draw = (tag, attributes, ...children) => {
  const node = document.createElementNS('http://www.w3.org/2000/svg', tag);
  for (const [name, value] of Object.entries(attributes)) node.setAttribute(name, value);
  node.append(...children);
  return node;
};

/* What was measured: English, Vietnamese, and what the sizes of it count. */
const STROKES = ['strokes on the page', 'nét trên trang'], PAGES = ['pages', 'trang'], NOTES = ['notes', 'ghi chú'];
const METRICS = {
  start: ['Start until your note is there', 'Mở app đến khi thấy ghi chú', PAGES],
  memory: ['Memory in use', 'Bộ nhớ đang dùng', PAGES],
  memory_peak: ['Most memory during the start', 'Bộ nhớ cao nhất lúc mở', PAGES],
  idle_cpu: ['Processor while nothing happens', 'CPU khi không làm gì', PAGES],
  pen_move: ['Drawing the line under the pen', 'Vẽ nét theo đầu bút', STROKES],
  pen_move_p95: ['Drawing the line, slowest 5%', 'Vẽ nét, 5% chậm nhất', STROKES],
  pen_up: ['Lifting the pen', 'Nhấc bút', STROKES],
  erase_strokes: ['Erasing whole strokes', 'Tẩy cả nét', STROKES],
  erase_parts: ['Erasing parts of strokes', 'Tẩy từng phần nét', STROKES],
  undo: ['Undo', 'Hoàn tác', STROKES],
  redo: ['Redo', 'Làm lại', STROKES],
  lasso_select: ['Selecting with the lasso', 'Khoanh chọn bằng lasso', STROKES],
  lasso_move: ['Moving the selection', 'Kéo phần đã chọn', STROKES],
  lasso_drop: ['Letting the selection go', 'Thả phần đã chọn', STROKES],
  open_page: ['Switching to another note', 'Chuyển sang ghi chú khác', STROKES],
  scroll_p95: ['Scrolling, slowest 5%', 'Cuộn trang, 5% chậm nhất', STROKES],
  scroll_worst: ['Scrolling, slowest picture', 'Cuộn trang, hình chậm nhất', STROKES],
  scroll_late: ['Late pictures while scrolling', 'Hình bị trễ khi cuộn', STROKES],
  zoom_sharp: ['Sharp again after zooming', 'Nét trở lại sau khi phóng to', STROKES],
  live_scroll_fps: ['Pictures a second, scrolling', 'Số hình mỗi giây khi cuộn'],
  live_scroll_p99: ['Slowest 1% of the pictures, scrolling', '1% hình chậm nhất khi cuộn'],
  live_write_fps: ['Pictures a second, writing', 'Số hình mỗi giây khi viết'],
  live_write_p99: ['Slowest 1% of the pictures, writing', '1% hình chậm nhất khi viết'],
  pages_open: ['Opening the library, one long note', 'Mở thư viện, một ghi chú dài', PAGES],
  pages_save: ['Saving one new stroke, one long note', 'Lưu một nét mới, một ghi chú dài', PAGES],
  pages_size: ['Library on the disk, one long note', 'Thư viện trên đĩa, một ghi chú dài', PAGES],
  notes_open: ['Opening the library, many notes', 'Mở thư viện, nhiều ghi chú', NOTES],
  notes_save: ['Saving one new stroke, many notes', 'Lưu một nét mới, nhiều ghi chú', NOTES],
  notes_size: ['Library on the disk, many notes', 'Thư viện trên đĩa, nhiều ghi chú', NOTES],
  note_open: ['Opening a .freeink file', 'Mở tệp .freeink', PAGES],
  note_save: ['Writing a .freeink file', 'Ghi tệp .freeink', PAGES],
  backup: ['Backup of all notes in one file', 'Sao lưu mọi ghi chú vào một tệp', PAGES],
  restore: ['Restoring that backup', 'Khôi phục bản sao lưu đó', PAGES],
  daily_backup: ['Automatic daily backup', 'Tự động sao lưu hằng ngày', PAGES],
  recovery: ['Recovery of a damaged library', 'Cứu thư viện bị hỏng', PAGES],
  pdf_open: ['Opening a PDF', 'Mở PDF', PAGES],
  pdf_open_blocked: ['Longest pause while a PDF opens', 'Lần khựng lâu nhất khi mở PDF', PAGES],
  pdf_scroll_p95: ['Scrolling a PDF, slowest 5%', 'Cuộn PDF, 5% chậm nhất', PAGES],
  pdf_text: ['Text you can still select after export', 'Chữ còn chọn được sau khi xuất', PAGES],
  pdf_export_short_size: ['Exported PDF (the original has 2.2 MB)', 'PDF xuất ra (bản gốc 2,2 MB)', PAGES],
  pdf_export_short: ['Exporting an annotated PDF', 'Xuất PDF đã ghi chú', PAGES],
  ink_export: ['Exporting 12,500 strokes to PDF', 'Xuất 12.500 nét ra PDF', PAGES],
  ink_export_size: ['Size of that PDF', 'Dung lượng PDF đó', PAGES],
  word_open: ['Opening a Word file', 'Mở tệp Word', PAGES],
  word_save: ['Saving a Word file', 'Lưu tệp Word'],
};
const MORE_IS_BETTER = new Set(['live_scroll_fps', 'live_write_fps', 'pdf_text']);
const TRENDS = {
  windows: ['Download for Windows', 'Tệp tải cho Windows'],
  mac: ['Download for Mac', 'Tệp tải cho Mac'],
  packages: ['Packages of others in the source', 'Gói của bên khác trong mã nguồn'],
};
const COMPARED = 'start:200 memory:200 pen_move_p95:400 undo:1600 erase_parts:1600 lasso_drop:1600 open_page:1600 scroll_p95:400 zoom_sharp:400 pages_open:200 pages_save:200 notes_save:200 note_open:50 ink_export:50 ink_export_size:50 pdf_open:15 pdf_text:15 word_open:'.split(' ');

const load = async () => {
  const answer = await fetch('performance.json');
  if (!answer.ok) throw new Error(answer.status);
  return answer.json();
};
let data;
try { data = await load(); } catch {
  const fail = () => document.querySelectorAll('[data-bars],[data-growth],[data-trend],[data-compare]').forEach(node =>
    node.replaceChildren(make('p', {className: 'chart-note', textContent: say('The measurements could not be loaded. Reload the page to try again.', 'Không tải được số đo. Tải lại trang để thử lại.')})));
  fail();
  document.addEventListener('languagechange', fail);
  return;
}

const parts = version => version.split('.').map(Number);
const later = (a, b) => parts(a).map((n, i) => n - parts(b)[i]).find(Boolean) || 0;
const versions = Object.keys(data.results).sort(later);
const kind = version => data.releases.find(r => r.version === version).web ? 'web' : 'native';
const lastWeb = versions.findLast(v => kind(v) === 'web'), latest = versions.at(-1);
const chosen = [lastWeb, latest];

const middle = list => { const s = [...list].sort((a, b) => a - b), half = s.length >> 1; return s.length % 2 ? s[half] : (s[half - 1] + s[half]) / 2; };
/* A Word file has as many pages as a version makes of it, so its size says nothing: any will do. */
const rounds = (version, id, x) => {
  const all = data.results[version]?.[id];
  return all && (all[x] ?? (METRICS[id]?.[2] && x !== '' ? undefined : Object.values(all)[0]));
};
const value = (...at) => { const all = rounds(...at); return all && middle(all); };
const number = (n, digits) => new Intl.NumberFormat(vi() ? 'vi' : 'en', {maximumFractionDigits: digits}).format(n);
const show = (n, unit) => {
  if (unit === 'ms' && n >= 1000) return number(n / 1000, 2) + ' s';
  return number(n, n >= 100 ? 0 : n >= 10 ? 1 : 2) + (unit === '%' ? '%' : unit ? ' ' + unit : '');
};
/* The measuring of the Electron versions is not finer than this. */
const shown = (version, id, x) => {
  const n = value(version, id, x), unit = data.units[id];
  return unit === 'ms' && n < 1 && kind(version) === 'web' ? '< 1 ms' : show(n, unit);
};
const sizes = id => id === 'word_open' ? [''] : [...new Set(versions.flatMap(v => Object.keys(data.results[v][id] ?? {})))].map(Number).sort((a, b) => a - b);
const name = id => say(...METRICS[id]);
const sized = (id, x) => { const of = METRICS[id][2]; return of && x !== '' ? `${number(x)} ${+x === 1 ? say(of[0].replace(/s$/, ''), of[1]) : say(...of)}` : ''; };

/* Buttons of which one is on. */
function choices(label, list, now, pick) {
  const group = make('div', {className: 'choices', role: 'group', ariaLabel: label});
  for (const [id, text] of list) {
    const button = make('button', {type: 'button', textContent: text, onclick: () => pick(id)});
    button.setAttribute('aria-pressed', String(id === now));
    button.dataset.pick = id;
    group.append(button);
  }
  return group;
}
/* Draws a figure again and leaves the keyboard where it was. */
function redraw(node, children) {
  const group = document.activeElement?.closest('.choices'), at = node.contains(group) && document.activeElement.dataset.pick;
  const index = group ? [...node.querySelectorAll('.choices')].indexOf(group) : -1;
  node.replaceChildren(...children);
  if (at) node.querySelectorAll('.choices')[index]?.querySelector(`[data-pick="${at}"]`)?.focus();
}
const legend = list => make('p', {className: 'legend'}, ...list.map(([style, text]) => make('span', {}, make('i', {className: style}), text)));
const kinds = () => legend([['web', say('Electron', 'Bản Electron')], ['native', say('Rust', 'Bản Rust')]]);

/* One bar for each version. */
document.querySelectorAll('[data-bars]').forEach(node => {
  const ids = node.dataset.bars.split(' ');
  let id = ids[0], x = node.dataset.size;
  const render = () => {
    const all = sizes(id);
    if (!all.map(String).includes(String(x))) x = all.at(-1);
    const unit = data.units[id], most = Math.max(...versions.map(v => Math.max(...rounds(v, id, x) ?? [0]))) || 1;
    const rows = versions.map(version => {
      const list = rounds(version, id, x), why = data.failed[version]?.[id];
      const row = make('tr', {className: kind(version)}, make('th', {scope: 'row', textContent: version}));
      if (!list) {
        row.append(make('td', {colSpan: 2, className: 'missing', textContent: why ? say('Fails', 'Bị lỗi') : say('No result', 'Không có số đo')}));
        return row;
      }
      const bar = make('i', {}), span = make('s', {}), low = Math.min(...list), high = Math.max(...list);
      bar.style.width = `${middle(list) / most * 100}%`;
      span.style.cssText = `left:${low / most * 100}%;width:${(high - low) / most * 100}%`;
      row.append(make('td', {}, make('span', {className: 'bar'}, bar, ...list.length > 1 ? [span] : [])), make('td', {textContent: shown(version, id, x)}));
      row.title = list.length > 1 ? `${say('Rounds', 'Các lượt đo')}: ${list.map(n => show(n, unit)).join(' · ')}` : '';
      return row;
    });
    const better = MORE_IS_BETTER.has(id) ? say('Longer is better.', 'Thanh dài hơn là tốt hơn.') : say('Shorter is better.', 'Thanh ngắn hơn là tốt hơn.');
    redraw(node, [
      ...ids.length > 1 ? [choices(say('Measurement', 'Số đo'), ids.map(i => [i, name(i)]), id, next => { id = next; render(); })] : [],
      make('div', {className: 'chart-head'}, make('h3', {textContent: name(id)}), kinds()),
      ...all.length > 1 ? [choices(say('Size', 'Cỡ'), all.map(n => [n, sized(id, n)]), +x, next => { x = next; render(); })] : [],
      make('table', {className: 'bars', ariaLabel: name(id)}, make('tbody', {}, ...rows)),
      make('p', {className: 'chart-note', textContent: `${better} ${all.length === 1 ? sized(id, all[0]) : ''}`}),
    ]);
  };
  render();
  document.addEventListener('languagechange', render);
});

/* A chart of lines that a pointer, a finger or the arrow keys read. Each line is {style, label, points: [x, y]}. */
function lines(series, {unit, ticks, tick, label, tell}) {
  const W = innerWidth < 640 ? 330 : 620, H = 270, left = 58, right = 14, top = 14, bottom = 34;
  const xs = series.flatMap(s => s.points.map(p => p[0])), low = Math.min(...xs), high = Math.max(...xs);
  const most = Math.max(...series.flatMap(s => s.points.map(p => p[1]))), power = 10 ** Math.floor(Math.log10(most / 4 || 1));
  const step = [1, 2, 2.5, 5, 10].map(n => n * power).find(n => most / n <= 4), roof = Math.ceil(most / step) * step;
  const px = x => left + (x - low) / (high - low || 1) * (W - left - right), py = y => H - bottom - y / roof * (H - top - bottom);
  const svg = draw('svg', {viewBox: `0 0 ${W} ${H}`, class: 'lines', role: 'img', tabindex: 0, 'aria-label': label});
  for (let y = 0; y <= roof + step / 2; y += step) svg.append(
    draw('line', {x1: left, x2: W - right, y1: py(y), y2: py(y), class: 'grid'}),
    draw('text', {x: left - 9, y: py(y) + 4, 'text-anchor': 'end'}, show(y, unit)));
  ticks.forEach(x => svg.append(draw('text', {x: px(x), y: H - 10, 'text-anchor': x === high ? 'end' : x === low ? 'start' : 'middle'}, tick(x))));
  const cross = draw('line', {y1: top, y2: H - bottom, class: 'cross'});
  svg.append(cross);
  for (const {style, points} of series) {
    svg.append(draw('polyline', {points: points.map(([x, y]) => `${px(x)},${py(y)}`).join(' '), class: style}));
    if (points.length < 12) points.forEach(([x, y]) => svg.append(draw('circle', {cx: px(x), cy: py(y), r: 4.5, class: style})));
  }
  const dots = series.map(s => draw('circle', {r: 5.5, class: s.style + ' now'}));
  svg.append(...dots);
  const tip = make('div', {className: 'tip', hidden: true}), stops = [...new Set(xs)].sort((a, b) => a - b);
  let at = stops.length - 1;
  const mark = index => {
    at = Math.max(0, Math.min(stops.length - 1, index));
    const x = stops[at];
    cross.setAttribute('x1', px(x)); cross.setAttribute('x2', px(x));
    series.forEach((s, i) => {
      const point = s.points.find(p => p[0] === x);
      dots[i].style.display = point ? '' : 'none';
      if (point) { dots[i].setAttribute('cx', px(x)); dots[i].setAttribute('cy', py(point[1])); }
    });
    tip.replaceChildren(make('strong', {textContent: tell(x)}), ...series.flatMap(s => {
      const point = s.points.find(p => p[0] === x);
      return point ? [make('span', {}, make('i', {className: s.style}), `${s.label}: ${show(point[1], unit)}`)] : [];
    }));
    tip.style.left = `${px(x) / W * 100}%`;
    tip.classList.toggle('flip', px(x) > W * .55);
    tip.hidden = false;
    svg.classList.add('reading');
  };
  const hide = () => { tip.hidden = true; svg.classList.remove('reading'); };
  svg.addEventListener('pointermove', event => {
    const box = svg.getBoundingClientRect(), x = (event.clientX - box.left) / box.width * W;
    mark(stops.reduce((best, stop, i) => Math.abs(px(stop) - x) < Math.abs(px(stops[best]) - x) ? i : best, 0));
  });
  svg.addEventListener('pointerdown', event => event.pointerType !== 'mouse' && svg.dispatchEvent(new PointerEvent('pointermove', event)));
  svg.addEventListener('pointerleave', hide);
  svg.addEventListener('focus', () => svg.matches(':focus-visible') && mark(at));
  svg.addEventListener('blur', hide);
  svg.addEventListener('keydown', event => {
    const move = {ArrowLeft: -1, ArrowRight: 1}[event.key];
    if (move) { event.preventDefault(); mark(at + move); }
  });
  tip.ariaLive = 'polite';
  return make('div', {className: 'plot'}, svg, tip);
}

/* The two versions that the table and the curves compare. */
function pickers() {
  return make('div', {className: 'pickers'}, ...chosen.map((now, i) => {
    const select = make('select', {ariaLabel: i ? say('Second version', 'Phiên bản thứ hai') : say('First version', 'Phiên bản thứ nhất')},
      ...versions.map(v => make('option', {value: v, textContent: `${v} · ${kind(v) === 'web' ? 'Electron' : 'Rust'}`, selected: v === now})));
    select.onchange = () => { chosen[i] = select.value; compared.forEach(render => render(select)); };
    return make('label', {}, make('i', {className: i ? 'second' : 'first'}), select);
  }));
}
const compared = [];
function follow(node, render) {
  const again = from => {
    const index = [...node.querySelectorAll('select')].indexOf(from);
    render();
    if (index >= 0) node.querySelectorAll('select')[index].focus();
  };
  render();
  compared.push(again);
  document.addEventListener('languagechange', render);
}

function change(id, a, b) {
  if (a === undefined || b === undefined) return ['', ''];
  const unit = data.units[id], up = MORE_IS_BETTER.has(id);
  if (unit === '%') return a === b ? ['', say('the same', 'như nhau')] : [(b > a) === up ? 'better' : 'worse', b > a ? say('more', 'nhiều hơn') : say('less', 'ít hơn')];
  if (unit === 'ms' && kind(chosen[0]) !== kind(chosen[1])) [a, b] = [Math.max(a, 1), Math.max(b, 1)];
  const times = b > a ? b / a : a / b;
  if (times < 1.1) return ['', say('about the same', 'gần như nhau')];
  const words = unit === 'MB' ? [['smaller', 'nhỏ hơn'], ['larger', 'lớn hơn']] : [['faster', 'nhanh hơn'], ['slower', 'chậm hơn']];
  const word = words[Number(b > a)];
  return [b < a ? 'better' : 'worse', say(`${number(times, 1)}× ${word[0]}`, `${word[1]} ${number(times, 1)} lần`)];
}
document.querySelectorAll('[data-compare]').forEach(node => follow(node, () => {
  const cell = (version, id, x) => {
    const n = value(version, id, x);
    return make('td', {textContent: n === undefined ? data.failed[version]?.[id] ? say('fails', 'bị lỗi') : '–' : shown(version, id, x)});
  };
  const rows = COMPARED.map(entry => {
    const [id, x] = entry.split(':'), [style, text] = change(id, ...chosen.map(v => value(v, id, x)));
    return make('tr', {}, make('th', {scope: 'row'}, name(id), make('small', {textContent: sized(id, x)})),
      cell(chosen[0], id, x), cell(chosen[1], id, x), make('td', {className: style, textContent: text}));
  });
  const head = make('tr', {}, ...[say('Measurement', 'Số đo'), ...chosen, say('Change', 'Thay đổi')].map(textContent => make('th', {scope: 'col', textContent})));
  node.replaceChildren(pickers(), make('div', {className: 'table-wrap'}, make('table', {className: 'compare'}, make('thead', {}, head), make('tbody', {}, ...rows))));
}));

/* How a measurement grows with the size, for the two chosen versions. */
document.querySelectorAll('[data-growth]').forEach(node => {
  const ids = node.dataset.growth.split(' ');
  let id = ids[0];
  const render = () => {
    const unit = data.units[id], all = sizes(id);
    const series = chosen.map((version, i) => ({style: i ? 'second' : 'first', label: version,
      points: all.map(x => [x, value(version, id, x)]).filter(p => p[1] !== undefined)})).filter(s => s.points.length);
    const table = make('table', {className: 'compare'},
      make('thead', {}, make('tr', {}, make('th', {scope: 'col', textContent: say(...METRICS[id][2])}), ...all.map(x => make('th', {scope: 'col', textContent: number(x)})))),
      make('tbody', {}, ...chosen.map(version => make('tr', {}, make('th', {scope: 'row', textContent: version}),
        ...all.map(x => { const n = value(version, id, x); return make('td', {textContent: n === undefined ? '–' : shown(version, id, x)}); })))));
    redraw(node, [
      choices(say('Measurement', 'Số đo'), ids.map(i => [i, name(i)]), id, next => { id = next; render(); }),
      make('div', {className: 'chart-head'}, make('h3', {textContent: name(id)}), pickers()),
      ...series.length ? [lines(series, {unit, ticks: all.filter((x, i) => !i || (x - all[i - 1]) / all.at(-1) > (innerWidth < 640 ? .08 : .04)), tick: x => x === all.at(-1) ? sized(id, x) : number(x), label: name(id), tell: x => sized(id, x)})] : [],
      make('div', {className: 'table-wrap'}, table),
    ]);
  };
  follow(node, render);
});

/* Every release: how big, and from how many parts. */
document.querySelectorAll('[data-trend]').forEach(node => {
  let id = 'windows';
  const render = () => {
    const list = data.releases, unit = id === 'packages' ? '' : 'MB', of = r => r[id] && (unit ? r[id] / 1e6 : r[id]);
    const series = ['web', 'native'].map(style => ({style, label: say(...TRENDS[id]),
      points: list.flatMap((r, i) => of(r) && r.web === (style === 'web') ? [[i, of(r)]] : [])}));
    const marks = list.flatMap((r, i) => ['0.2.0', '1.1.0', '1.5.0', list.at(-1).version].includes(r.version) ? [i] : []);
    redraw(node, [
      choices(say('Measurement', 'Số đo'), Object.keys(TRENDS).map(i => [i, say(...TRENDS[i])]), id, next => { id = next; render(); }),
      make('div', {className: 'chart-head'}, make('h3', {textContent: say(...TRENDS[id])}), kinds()),
      lines(series, {unit, ticks: marks, tick: i => list[i].version, label: say(...TRENDS[id]),
        tell: i => `${list[i].version} · ${new Date(list[i].date).toLocaleDateString(vi() ? 'vi' : 'en-GB', {day: 'numeric', month: 'short', year: 'numeric', timeZone: 'UTC'})}`}),
      make('p', {className: 'chart-note', textContent: say('All releases, oldest first.', 'Mọi bản phát hành, từ cũ đến mới.')}),
    ]);
  };
  render();
  document.addEventListener('languagechange', render);
});

/* The numbers at the top: the last Electron version and the latest one. */
const facts = () => document.querySelectorAll('[data-fact]').forEach(node => {
  const [id, x] = node.dataset.fact.split(':'), [from, to] = [lastWeb, latest].map(v => value(v, id, x));
  node.replaceChildren(make('span', {textContent: show(from, data.units[id])}), ' → ', make('strong', {textContent: show(to, data.units[id])}));
});
facts();
document.addEventListener('languagechange', facts);
const machine = () => document.querySelectorAll('[data-machine]').forEach(node => {
  const m = data.machine;
  node.textContent = {chip: `${m.chip}, ${m.cores} ${say('cores', 'nhân')}`, memory: `${m.memory} GB`, system: m.system, rust: `Rust ${m.rust}`,
    measured: new Date(data.measured).toLocaleDateString(vi() ? 'vi' : 'en-GB', {day: 'numeric', month: 'long', year: 'numeric', timeZone: 'UTC'})}[node.dataset.machine];
});
machine();
document.addEventListener('languagechange', machine);
document.querySelectorAll('[data-pair]').forEach(node => { node.textContent = `${lastWeb} → ${latest}`; });
})();
