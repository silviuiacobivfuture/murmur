// Turns untrusted text and raw numbers into something safe and readable, with
// the same words as the window.

const MINUTE = 60000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

// Removes control characters, and those that hide or reorder text. Everything
// shown passes through here, since most of it comes from other machines. Line
// breaks and tabs stay.
function clean(text) {
  return String(text).replace(
    /[\u0000-\u0008\u000b-\u001f\u007f-\u009f\u00ad\u061c\u180e\u200b\u200e\u200f\u2028-\u202e\u2060-\u206f\ufeff\ufff9-\ufffb\u{e0000}-\u{e0fff}]/gu, '');
}

// The start of a text on one line, for lists and tooltips.
function oneLine(text, limit) {
  // Reading only the start keeps this cheap for very long texts.
  const start = text.slice(0, limit * 4);
  const words = clean(start).split(/\s+/).filter(Boolean).join(' ');
  const letters = [...words];
  return letters.length > limit || start.length < text.length ? `${letters.slice(0, limit).join('')}…` : words;
}

// A text cut to at most `limit` characters, and whether it was cut.
function excerpt(text, limit) {
  if (text.length <= limit) return [text, false];
  // Never cuts a character in half.
  const end = /[\ud800-\udbff]/.test(text[limit - 1]) ? limit - 1 : limit;
  return [text.slice(0, end), true];
}

const plural = (count, one, many) => `${count} ${count === 1 ? one : many}`;

// The computer's clock, so that a wrong clock on the phone changes nothing.
const now = () => Date.now() + state.skew;

function span(since) {
  const elapsed = Math.max(0, now() - since);
  if (elapsed < MINUTE) return 'under a minute';
  if (elapsed < HOUR) return `${Math.floor(elapsed / MINUTE)} min`;
  if (elapsed >= DAY) return plural(Math.floor(elapsed / DAY), 'day', 'days');
  const minutes = Math.floor((elapsed % HOUR) / MINUTE);
  return `${Math.floor(elapsed / HOUR)} h${minutes ? ` ${minutes} min` : ''}`;
}

// 0 means that murmur was not there when it began.
const lasting = (word, since) => (since ? `${word} for ${span(since)}` : word);

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
const DAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
const two = (number) => String(number).padStart(2, '0');

function when(millis) {
  const elapsed = Math.max(0, now() - millis);
  if (elapsed < MINUTE) return 'just now';
  if (elapsed < HOUR) return `${Math.floor(elapsed / MINUTE)} min ago`;
  if (elapsed < DAY) return `${Math.floor(elapsed / HOUR)} h ago`;
  const date = new Date(millis);
  const day = `${date.getDate()} ${MONTHS[date.getMonth()]}`;
  return elapsed < 300 * DAY
    ? `${day}, ${two(date.getHours())}:${two(date.getMinutes())}`
    : `${day} ${date.getFullYear()}`;
}

// The exact local date and time, for tooltips.
function exact(millis) {
  const date = new Date(millis);
  if (Number.isNaN(date.getTime())) return 'unknown time';
  return `${DAYS[date.getDay()]} ${date.getDate()} ${MONTHS[date.getMonth()]} ${date.getFullYear()}, `
    + [date.getHours(), date.getMinutes(), date.getSeconds()].map(two).join(':');
}

function size(bytes) {
  if (bytes < 1000) return `${bytes} B`;
  const units = ['kB', 'MB', 'GB', 'TB', 'PB'];
  let value = bytes / 1000;
  let unit = 0;
  while (value >= 999.5 && unit < units.length - 1) {
    value /= 1000;
    unit += 1;
  }
  return `${value.toFixed(value < 9.95 ? 1 : 0)} ${units[unit]}`;
}

function latency(micros) {
  if (micros < 1000) return 'under 1 ms';
  if (micros < 10000) return `${(micros / 1000).toFixed(1)} ms`;
  if (micros < 1000000) return `${Math.floor(micros / 1000)} ms`;
  return `${(micros / 1000000).toFixed(1)} s`;
}

const hex = (bytes) => bytes.map((byte) => byte.toString(16).padStart(2, '0')).join('');
const idOf = (entry) => `${hex(entry.author)}.${entry.sequence}`;
// An address as text: `agent@machine`. A team is `@team`.
const at = (address) => `${address.agent}@${address.machine}`;
const isTeam = (recipient) => recipient.startsWith('@');
function address(text) {
  const [agent, machine] = text.split('@');
  return { agent, machine };
}

const LABEL_RULE = 'names are 1 to 63 lowercase letters, digits or hyphens, and cannot start or end with a hyphen';
const isLabel = (text) => /^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$/.test(text);
const isRecipient = (text) => {
  const parts = text.split('@');
  return parts.length === 2 && isLabel(parts[1]) && (parts[0] === '' || isLabel(parts[0]));
};
// Turns what somebody typed into a name that is allowed.
const toLabel = (text) =>
  text.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+/, '').slice(0, 63).replace(/-+$/, '');

// Whether typed letters are in any of these texts.
const contains = (query, ...texts) => {
  const letters = query.trim().toLowerCase();
  return texts.some((text) => text.toLowerCase().includes(letters));
};
