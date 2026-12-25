// This browser's own settings. They are a convenience, so if they cannot be
// kept the defaults apply.

const THEMES = ['dark', 'light', 'system'];
const COLOURS = { dark: '#101216', light: '#eceef2' };
const wantsDark = matchMedia('(prefers-color-scheme: dark)');

const prefs = {
  theme: 'dark',
  // Problems up to this time were dismissed.
  seen: 0,
};

function loadPrefs() {
  try {
    const saved = JSON.parse(localStorage.getItem('murmur')) || {};
    if (THEMES.includes(saved.theme)) prefs.theme = saved.theme;
    if (Number.isFinite(saved.seen)) prefs.seen = saved.seen;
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

function applyTheme() {
  const system = wantsDark.matches ? 'dark' : 'light';
  const theme = prefs.theme === 'system' ? system : prefs.theme;
  document.documentElement.dataset.theme = theme;
  document.querySelector('meta[name=theme-color]').content = COLOURS[theme];
}

wantsDark.addEventListener('change', applyTheme);
