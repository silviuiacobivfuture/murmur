// Which sounds the Human hears, and on which machine, as part of the settings.

const sounds = { state: null, failure: null, at: 0, loading: false };

async function loadSounds() {
  if (sounds.loading) return;
  sounds.loading = true;
  try {
    sounds.state = await call('asks/sounds', { ask: 'show' }, 25000, '');
    sounds.failure = null;
  } catch (failure) {
    sounds.failure = failure;
  }
  sounds.loading = false;
  sounds.at = Date.now();
  draw();
}

const setSounds = (change, done) => act({ kind: 'sounds', path: 'asks/sounds', body: { ask: 'set', change }, done, after: loadSounds });
const clock = (millis) => { const date = new Date(millis); return `${two(date.getHours())}:${two(date.getMinutes())}`; };
const atTime = (minutes) => `${two(Math.floor(minutes / 60))}:${two(minutes % 60)}`;

// 22:40 today, and with the day if it is another one.
const endOfPause = (until) => (new Date(until).toDateString() === new Date(now()).toDateString() ? clock(until)
  : `${new Date(until).toLocaleDateString('en-GB', { weekday: 'short', day: 'numeric', month: 'short' })}, ${clock(until)}`);
const pauseUntil = (until) => setSounds({ set: 'pause', until }, `No sound until ${endOfPause(until)}`);
const pauseSounds = () => pauseUntil(Math.round(now()) + HOUR);

// As `tomorrow` in murmur-proto: the next 8 in the morning that is more than 4 hours away.
function untilTomorrow() {
  const date = new Date(now());
  const minute = date.getHours() * 60 + date.getMinutes();
  let away = (480 + 1440 - minute) % 1440;
  if (away <= 240) away += 1440;
  return Math.floor(now() / MINUTE) * MINUTE + away * MINUTE;
}

const VOLUMES = [[0, 'None'], [30, 'Low'], [60, 'Medium'], [100, 'High']];
const WHY_THERE = {
  chosen: 'you chose it',
  used: 'you used it last',
  left: 'no better one can play now',
};

function whatPlays({ settings, silence, plays }) {
  if (silence === 'off') return ['PROHIBIT', 'plain', 'You hear nothing.'];
  if (silence === 'paused') return ['CLOCK', 'warn', `Paused until ${endOfPause(settings.paused_until)}.`];
  if (silence === 'quiet_hours') return ['MOON', 'plain', `It is quiet until ${atTime(settings.quiet.to)}.`];
  if (!plays) return ['WARNING', 'warn', 'None of your machines can play a sound now.'];
  const on = plays.page ? `the page on ${oneLine(plays.page, 40)}` : plays.machine;
  return ['CHECK_CIRCLE', 'good', `The next sound plays on ${on}: ${WHY_THERE[plays.why] || WHY_THERE.left}.`];
}

const volumeWord = (volume) => (VOLUMES.find(([value]) => value === volume) || [0, `${volume} %`])[1];

// Another machine does it itself, with the yes of the Human for that.
const thereAsk = (one, ask) => (one.is_this
  ? { path: 'asks/sounds', body: ask }
  : { path: 'asks/control', patience: 80000, body: { ask: 'do', machine: one.name, change: { request: 'sounds', ...ask } } });

function aboutMachine(one) {
  const isKnown = one.volume !== null && one.volume !== undefined;
  let what = 'Can play';
  if (!one.online) what = 'Offline';
  else if (!isKnown) what = 'It did not answer. Its murmur can be too old';
  else if (one.problem) what = `Passed over: ${oneLine(one.problem.message, 120)}`;
  else if (!one.volume) what = 'Passed over: no volume';
  if (one.is_this) return `It serves this page. ${what}`;
  return one.online && Number.isFinite(one.used) ? `${what}. Used ${when(now() - one.used)}` : what;
}

function machineSound(one) {
  const canHear = one.online && Number.isFinite(one.volume);
  const choose = (volume) => act({ kind: 'sounds', ...thereAsk(one, { ask: 'volume', volume }), done: `Volume on ${one.name}: ${volumeWord(volume).toLowerCase()}`, after: loadSounds });
  const play = () => act({ kind: 'sound-test', ...thereAsk(one, { ask: 'test' }), on: one.name, after: loadSounds });
  const typed = `volume-of-${one.name}`;
  const chose = (volume) => (volume === 'other' ? startEdit(typed, `${one.volume}`) : choose(volume));
  return [setting(one.name, aboutMachine(one), canHear && h('div', { class: 'line' },
    menuButton(`volume-${one.name}`, `Volume on ${one.name}: ${volumeWord(one.volume)}`, volumeWord(one.volume), volumeChoices(), one.volume, chose),
    button('Play', play, { 'aria-label': `Play a sound on ${one.name}`, blocked: one.volume ? null : 'The volume is 0' }))),
  volumeRow(typed, `Volume on ${one.name}`, choose)];
}

const volumeChoices = () => [...VOLUMES.map(([value, name]) => [value, name, '']), ['other', 'Other', '']];
const volumeRow = (id, name, choose) => typedRow(id, name, 'Write a number from 0 to 100. With 0, another machine plays.', (text) => wholeNumber(text, 100), choose);

// The page is a place of its own, with its own volume.
function thisPage() {
  const choose = (volume) => {
    prefs.volume = volume;
    savePrefs();
    tellPresence();
    draw();
  };
  const about = !prefs.volume ? 'Passed over: no volume' : canPlay() ? 'Can play while you look at it' : 'A browser wants one touch of the page first';
  const chose = (volume) => (volume === 'other' ? startEdit('volume-of-page', `${prefs.volume}`) : choose(volume));
  return [setting('This page', about, h('div', { class: 'line' },
    menuButton('volume-page', `Volume on this page: ${volumeWord(prefs.volume)}`, volumeWord(prefs.volume), volumeChoices(), prefs.volume, chose),
    button('Play', () => hearSound('call'), { 'aria-label': 'Play a sound on this page', blocked: prefs.volume ? null : 'The volume is 0' }))),
  volumeRow('volume-of-page', 'Volume on this page', choose)];
}

function machineChoice({ chosen, machines: all }) {
  const options = [[null, 'The one I used last', 'However long ago that was. If it is off or has no volume, another one plays.'],
    ...all.map(({ name }) => [name, name, 'Always this one. If it is off or muted, another one plays.'])];
  const choose = (machine) => setSounds({ set: 'machine', machine }, machine ? `${machine} plays, if it is on` : 'The machine that you used last plays');
  const word = chosen || options[0][1];
  return setting('Machine that plays', 'Only one machine plays at a time.',
    menuButton('sound-machine', `Machine that plays: ${word}`, word, options, chosen || null, choose));
}

// As `QuietHours::parse` in murmur-proto.
function readHours(text) {
  const [, ...parts] = /^(\d{1,2})(?::(\d{1,2}))?\s*-\s*(\d{1,2})(?::(\d{1,2}))?$/.exec(text) || [];
  const [fromHour, fromMinute, toHour, toMinute] = parts.map((part) => Number(part || 0));
  if (!parts.length || fromHour > 23 || toHour > 23 || fromMinute > 59 || toMinute > 59) return null;
  const hours = { from: fromHour * 60 + fromMinute, to: toHour * 60 + toMinute };
  return hours.from === hours.to ? null : hours;
}

// The pause in milliseconds. A forgotten one would hide what the Human wants to know.
function readPause(text) {
  const [, number, unit] = /^(\d{1,5})\s*(m|h|d)(?:in|inutes?|ours?|ays?)?$/.exec(text.toLowerCase()) || [];
  const millis = Number(number) * ({ h: HOUR, d: 24 * HOUR }[unit] || MINUTE);
  return millis > 0 && millis <= 168 * HOUR ? millis : null;
}

function quietLines({ settings: { quiet, not_in_front: isQuietInFront } }) {
  const change = (hours) => setSounds({ set: 'quiet', hours }, hours ? `No sound from ${atTime(hours.from)} to ${atTime(hours.to)}` : 'There are no quiet hours');
  const pick = (id, name, current, other, choose) => {
    const free = Array.from({ length: 24 }, (_, hour) => hour * 60).filter((at) => at !== other);
    return menuButton(id, `${name}: ${atTime(current)}`, atTime(current), free.map((at) => [at, atTime(at), '']), current, choose);
  };
  const look = (event) => {
    const on = event.target.checked;
    setSounds({ set: 'not_in_front', on }, on ? 'No sound while you look at murmur' : 'Sounds also while you look at murmur');
    draw();
  };
  return [
    setting('Quiet hours', 'By the clock of the machine that plays.', segmented('Quiet hours', [[true, 'MOON', 'On'], [false, 'PROHIBIT', 'Off']], Boolean(quiet), (on) => {
      if (on !== Boolean(quiet) && isOnline()) change(on ? { from: 1320, to: 420 } : null);
    }, blocked())),
    quiet && h('div', { key: 'quiet times', class: 'line' }, word('From'),
      pick('quiet-from', 'Quiet from', quiet.from, quiet.to, (from) => change({ ...quiet, from })), word('to'),
      pick('quiet-to', 'Quiet to', quiet.to, quiet.from, (to) => change({ ...quiet, to })),
      button('Other times', () => startEdit('quiet-hours', `${atTime(quiet.from)}-${atTime(quiet.to)}`), { 'aria-label': 'Other quiet hours', blocked: blocked() })),
    quiet && typedRow('quiet-hours', 'Quiet hours', 'Write two times, such as 22:15-07:00.', readHours, change),
    h('label', { key: 'look', class: 'line permission' }, h('input', { type: 'checkbox', id: 'sound-look', checked: isQuietInFront, disabled: Boolean(blocked()), onchange: look }),
      word('No sound while I look at murmur', 'medium')),
  ];
}

// One part of the settings that needs what the computer knows about sounds.
function soundPart(key, lines) {
  if (!sounds.loading && Date.now() - sounds.at > 30000) loadSounds();
  const { state: known, failure } = sounds;
  if (!known && failure) return block({ key }, failureLines(failure), line(button('Try again', loadSounds)));
  return known ? block({ key }, lines(known)) : ghost(key, 'Asking', lines(soundsBefore()));
}
const newsSettings = () => soundPart('news', newsLines);
const soundSettings = () => soundPart('sounds', soundLines);
const quietSettings = () => soundPart('quiet', quietLines);

// How it usually is, to keep its room until the answer is there.
const soundsBefore = () => ({
  settings: { on: true, chosen: {}, quiet: null, paused_until: 0, not_in_front: false }, silence: null, plays: { machine: thisMachine(), why: 'used' }, chosen: null,
  machines: machines().filter((machine) => !machine.is_foreign).map(({ name, online, is_this: isThis }) => ({ name, online, is_this: isThis, volume: online ? 60 : null, used: 0 })),
});

function soundLines(known) {
  const { settings } = known;
  const [glyph, tone, words] = whatPlays(known);
  const pause = menuButton('sound-pause', 'Pause sounds', 'Pause',
    [['half', 'For 30 minutes', 'On all your machines.'], ['hour', 'For 1 hour', 'On all your machines.'], ['hours', 'For 4 hours', 'On all your machines.'], ['tomorrow', 'Until tomorrow', 'Until 8:00, on all your machines.'], ['other', 'Other', 'You write how long.']], null,
    (how) => (how === 'other' ? startEdit('pause-for', '') : pauseUntil(how === 'tomorrow' ? untilTomorrow() : Math.round(now()) + { half: HOUR / 2, hour: HOUR, hours: 4 * HOUR }[how])));
  return [
    h('div', { class: 'line wraps' }, word('On all your machines', 'medium'), segmented('Sounds', [[true, 'BELL_RINGING', 'On'], [false, 'PROHIBIT', 'Off']], settings.on, (on) => {
      if (on !== settings.on && isOnline()) setSounds({ set: 'on', on }, on ? 'Sounds are on' : 'Sounds are off');
    }, blocked())),
    h('p', { class: 'line' }, icon(glyph, 20, tone), h('span', { class: 'grow' }, words)),
    settings.on && [
      line(known.silence === 'paused' ? button('End the pause', () => setSounds({ set: 'pause', until: 0 }, 'Sounds are on again')) : pause),
      known.silence !== 'paused' && typedRow('pause-for', 'No sound for', 'Write a time such as 90m, 3h or 2d. At most 7d.', readPause, (millis) => pauseUntil(Math.round(now()) + millis)),
      machineChoice(known),
      known.machines.map(machineSound),
      thisPage(),
    ],
  ];
}

Object.assign(CARD_TEXTS, {
  sounds: [() => 'The sounds are unchanged', ({ done }) => done],
  'sound-test': [({ on }) => `${on} did not play a sound`, ({ on }) => `${on} played a sound`],
});
