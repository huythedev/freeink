'use strict';

const topics = [...document.querySelectorAll('[data-step]')];
const screenButton = document.querySelector('.tour-screen');
const canvas = screenButton.querySelector('.tour-canvas');
const image = canvas.querySelector('img');
const spot = canvas.querySelector('.spotlight');
const view = document.querySelector('.tour-view');
const back = document.querySelector('.tour-back');
const next = document.querySelector('.tour-next');
const notes = document.getElementById('instructions').children;
const count = document.querySelector('.step-count');
let step = 0;

function setFocus(on) {
  spot.hidden = !on;
  canvas.classList.toggle('focused', on);
  view.children[0].hidden = !on;
  view.children[1].hidden = on;
  screenButton.setAttribute('aria-label', (step ? view : next).innerText.trim());
}

function updateImage(focused) {
  const topic = topics[step - 1];
  const strip = topics[0].parentElement;
  strip.scrollLeft = topic ? topic.offsetLeft - (strip.clientWidth - topic.offsetWidth) / 2 : 0;
  const name = topic?.dataset.image || 'freeink-editor';
  const src = 'assets/' + name + (document.documentElement.lang === 'vi' ? '-vi' : '') + '.png';
  if (image.getAttribute('src') !== src) image.src = src;
  setFocus(focused);
}

function showStep(index) {
  step = index;
  const topic = topics[index - 1];
  topics.forEach(button => {
    if (button === topic) button.setAttribute('aria-current', 'step');
    else button.removeAttribute('aria-current');
  });
  for (const [i, note] of Array.from(notes).entries()) note.hidden = i !== index;
  count.textContent = index ? index + ' / ' + topics.length : 'FreeInk 1.8.0';
  if (!topic && (document.activeElement === back || document.activeElement === view)) next.focus({preventScroll:true});
  back.hidden = view.hidden = !topic;
  next.children[0].hidden = !!topic;
  next.children[1].hidden = !topic || index === topics.length;
  next.children[2].hidden = index !== topics.length;
  if (topic) {
    // Boxes use native screenshot pixels. Scale around a point that keeps both edges in view.
    const [x, y, w, h] = topic.dataset.box.split(' ').map(Number);
    const W = Number(image.getAttribute('width')), H = Number(image.getAttribute('height'));
    spot.style.left = x / W * 100 + '%';
    spot.style.top = y / H * 100 + '%';
    spot.style.width = w / W * 100 + '%';
    spot.style.height = h / H * 100 + '%';
    canvas.style.transformOrigin = x / (W - w) * 100 + '% ' + y / (H - h) * 100 + '%';
    canvas.style.setProperty('--zoom', Math.min(3, .9 * W / w, .9 * H / h));
  }
  updateImage(Boolean(topic));
}

function go(index) {
  showStep(index);
  const url = new URL(location.href);
  url.hash = topics[index - 1]?.dataset.step || '';
  history.replaceState(null, '', url);
}

function openLink() {
  showStep(topics.findIndex(button => button.dataset.step === location.hash.slice(1)) + 1);
}

topics.forEach((button, index) => button.addEventListener('click', () => go(index + 1)));
back.addEventListener('click', () => go(step - 1));
next.addEventListener('click', () => go(step === topics.length ? 0 : step + 1));
view.addEventListener('click', () => setFocus(spot.hidden));
screenButton.addEventListener('click', () => step ? setFocus(spot.hidden) : go(1));
document.addEventListener('keydown', event => {
  if (event.target.closest('header, footer')) return;
  if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
  if (event.key === 'ArrowRight' && step < topics.length) go(step + 1);
  else if (event.key === 'ArrowLeft' && step) go(step - 1);
  else if (event.key === 'Escape' && step) go(0);
  else return;
  event.preventDefault();
  if (event.target.closest('.topics')) (topics[step - 1] || topics[0]).focus({preventScroll:true});
});
window.addEventListener('hashchange', openLink);
document.addEventListener('languagechange', () => updateImage(!spot.hidden));
openLink();
