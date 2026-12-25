// Tooltips. The first line explains, the others are details. A touch on
// something that cannot be used shows the reason.

const tip = { timer: null, over: null };

function showTip(element) {
  const box = document.getElementById('tip');
  const text = element.isConnected && element.getAttribute('data-tip');
  if (!text) return;
  // A dialog is above everything else, so the tooltip has to be inside.
  const parent = element.closest('dialog') || document.body;
  if (box.parentNode !== parent) parent.append(box);
  const [first, ...more] = text.split('\n');
  box.replaceChildren(h('p', null, first), ...more.map((detail) => h('p', { class: 'faint' }, detail)));
  box.hidden = false;
  const about = element.getBoundingClientRect();
  const { width, height } = box.getBoundingClientRect();
  const left = Math.min(about.left, innerWidth - width - 8);
  const below = about.bottom + 6;
  box.style.left = `${Math.max(8, left)}px`;
  box.style.top = `${below + height > innerHeight - 8 ? Math.max(8, about.top - height - 6) : below}px`;
}

function hideTip() {
  clearTimeout(tip.timer);
  tip.over = null;
  document.getElementById('tip').hidden = true;
}

document.addEventListener('pointerover', (event) => {
  const element = event.target.closest && event.target.closest('[data-tip]');
  if (element === tip.over) return;
  hideTip();
  if (!element || event.pointerType !== 'mouse' || event.buttons) return;
  tip.over = element;
  tip.timer = setTimeout(() => showTip(element), 400);
});
document.addEventListener('pointerdown', hideTip);
document.addEventListener('scroll', hideTip, true);
document.addEventListener('keydown', hideTip);
document.addEventListener('click', (event) => {
  const element = event.target.closest && event.target.closest('[data-why]');
  if (!element) return;
  showTip(element);
  tip.timer = setTimeout(hideTip, 4000);
});
