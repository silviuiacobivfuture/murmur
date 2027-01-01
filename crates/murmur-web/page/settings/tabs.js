// The settings: one tab at a time, and a field that finds a setting in all of them. The
// tabs are one stop for Tab, and the arrows go from one to the next.

// Kept while murmur is open.
const settingsNow = { tab: 'general', query: '' };

// On a phone the tabs are wider than the screen.
const showTab = () => requestAnimationFrame(() => document.getElementById(`tab-${settingsNow.tab}`)?.scrollIntoView({ block: 'nearest', inline: 'center' }));

function openTabOf(id) {
  Object.assign(settingsNow, { tab: id, query: '' });
  draw();
  showTab();
}

function stepTab(ids, event) {
  const now = ids.indexOf(settingsNow.tab);
  const by = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[event.key];
  const place = { Home: 0, End: ids.length - 1 }[event.key] ?? (by && (now + by + ids.length) % ids.length);
  if (place === undefined) return;
  event.preventDefault();
  openTabOf(ids[place]);
  wantFocus(`tab-${ids[place]}`);
}

// A setting has its name on its line, and the keyboard goes to what changes it.
function markSetting(part, name) {
  const found = [...document.getElementById(`part-${part}`).querySelectorAll('.medium')].find((one) => one.textContent === name);
  if (!found) return;
  const place = found.closest('.wraps, .state-line, label') || found;
  place.scrollIntoView({ block: 'center' });
  const control = place.querySelector('[aria-checked="true"]') || place.querySelector('input, button');
  if (control) control.focus({ focusVisible: true, preventScroll: true });
}

function goToSetting({ part, setting: name }) {
  settingsNow.query = '';
  jumpLater('settings', part, name && (() => markSetting(part, name)));
}

function clearSearch(event) {
  if (event.key !== 'Escape' || !settingsNow.query) return false;
  event.preventDefault();
  event.stopPropagation();
  settingsNow.query = '';
  wantFocus('setting-search');
  return true;
}

const searchSettings = (found) => field('setting-search', 'Find a setting', settingsNow.query, (query) => { settingsNow.query = query; }, {
  icon: 'MAGNIFYING_GLASS', enterkeyhint: 'go',
  onkeydown: (event) => {
    if (clearSearch(event) || !found.length || event.isComposing) return;
    if (event.key === 'Enter') goToSetting(found[0]);
    else if (event.key === 'ArrowDown') document.getElementById('found-0').focus({ focusVisible: true });
    else return;
    event.preventDefault();
    event.stopPropagation();
  },
});

const foundSettings = (found) => h('div', { key: 'found', id: 'scroll-settings', class: 'scroll edge', onkeydown: (event) => { clearSearch(event); } }, h('div', { class: 'column' },
  h('p', { class: 'small soft', role: 'status' }, found.length ? plural(found.length, 'setting', 'settings') : 'No setting has these words'),
  h('div', { class: 'lines' }, found.map((one, index) => row({ key: `${one.part} ${one.title}`, id: `found-${index}`, height: null, class: 'row bleed setting-found', name: `${one.title}, in ${one.tab}` }, () => goToSetting(one),
    icon(one.glyph, 20), h('span', { class: 'lines grow' }, word(one.title, 'medium'), h('span', { class: 'small soft' }, one.where)))))));

const tabPanel = ([tab, , , parts]) => h('div', { key: `tab ${tab}`, id: 'scroll-settings', class: 'scroll edge', role: 'tabpanel', 'aria-labelledby': `tab-${tab}` },
  h('div', { class: 'column' }, parts.map(([id, title, about, make]) => h('section', { key: id, id: `part-${id}`, class: 'part', 'aria-labelledby': `title-${id}` },
    h('h2', { id: `title-${id}`, class: 'heading', tabindex: '-1' }, title), h('p', { class: 'small soft part-about' }, about), make()))));

function settingsTabs() {
  const tabs = tabsOfSettings();
  // Something led to one of the parts, which is in another tab perhaps.
  const wanted = nextJump && nextJump.name === 'settings' && tabs.find(([, , , parts]) => parts.some(([id]) => id === nextJump.id));
  if (wanted) Object.assign(settingsNow, { tab: wanted[0], query: '' });
  if (wanted || !document.getElementById('settings-tabs')) showTab();
  const { tab: now, query } = settingsNow;
  const isSearching = query.trim() !== '';
  const found = isSearching ? findSettings(tabs, query) : [];
  const search = searchSettings(found);
  const ids = tabs.map(([id]) => id);
  return [
    isNarrow() ? [header('Settings', ''), h('div', { key: 'search', class: 'line setting-search' }, search)] : header('Settings', '', h('div', { class: 'line setting-search' }, search)),
    h('div', { key: 'settings', class: 'sections' },
      h('div', { id: 'settings-tabs', class: 'jumps', role: 'tablist', 'aria-label': 'Settings', 'aria-orientation': isNarrow() ? 'horizontal' : 'vertical', onkeydown: (event) => stepTab(ids, event) },
        tabs.map(([id, glyph, title]) => h('button', {
          type: 'button', id: `tab-${id}`, role: 'tab', class: `row jump ${id === now && !isSearching ? 'selected' : ''}`,
          'aria-selected': String(id === now && !isSearching), 'aria-controls': 'scroll-settings', tabindex: id === now ? 0 : -1, onclick: () => openTabOf(id),
        }, icon(glyph, 20), word(title)))),
      isSearching ? foundSettings(found) : tabPanel(tabs.find(([id]) => id === now))),
  ];
}
