// This browser's own settings. They are a convenience, so if they cannot be
// kept the defaults apply.

const THEMES = ['dark', 'light', 'system'];
const COLOURS = { dark: '#131418', light: '#f7f7f9' };
const wantsDark = matchMedia('(prefers-color-scheme: dark)');

const prefs = {
  theme: 'dark',
  layout: 'murmur',
  // Whether single letters do something. Some who dictate need them off.
  letters: true,
  // Of the sounds that this page plays.
  volume: 60,
  // How the list of agents is ordered.
  agentsBy: 'machine',
  // By room: problems up to this time were dismissed.
  seen: {},
};

function loadPrefs() {
  try {
    const saved = JSON.parse(localStorage.getItem('murmur')) || {};
    if (THEMES.includes(saved.theme)) prefs.theme = saved.theme;
    if (saved.layout === 'herdr') prefs.layout = saved.layout;
    prefs.letters = saved.letters !== false;
    if (saved.volume >= 0 && saved.volume <= 100) prefs.volume = saved.volume;
    if (saved.agentsBy === 'project') prefs.agentsBy = saved.agentsBy;
    if (saved.seen && typeof saved.seen === 'object') prefs.seen = saved.seen;
  } catch {
    // Damaged, or storage is not allowed.
  }
  applyTheme();
}

function savePrefs() {
  try {
    localStorage.setItem('murmur', JSON.stringify(prefs));
  } catch {
    // It still applies until the page is closed.
  }
}

const seenUntil = (room = here.id) => Number(prefs.seen[room || '']) || 0;

function applyTheme() {
  const system = wantsDark.matches ? 'dark' : 'light';
  const theme = prefs.theme === 'system' ? system : prefs.theme;
  document.documentElement.dataset.theme = theme;
  document.querySelector('meta[name=theme-color]').content = COLOURS[theme];
}

wantsDark.addEventListener('change', applyTheme);
