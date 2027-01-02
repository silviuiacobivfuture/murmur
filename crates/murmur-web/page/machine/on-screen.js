// What murmur shows on the screen of a machine by itself: who draws the notifications,
// where they are, and the card with the progress of files. In the settings, and on the
// page of each machine.

// As `BoxStyle::about` in murmur-proto.
const BOX_STYLES = {
  system: 'Your desktop shows the notifications, in its own look and at its own place.',
  murmur: 'murmur shows its own boxes, at the place that you choose below. The types and the buttons stay the same.',
};
// As `Spot` in murmur-proto: row by row, as on a screen.
const SPOTS = [
  ['top_left', 'Top left'], ['top', 'Top'], ['top_right', 'Top right'],
  ['left', 'Left'], ['middle', 'Middle'], ['right', 'Right'],
  ['bottom_left', 'Bottom left'], ['bottom', 'Bottom'], ['bottom_right', 'Bottom right'],
];
const FIRST_PLACES = { boxes: { spot: 'top_right', monitor: 'pointer', edge: 24 }, files: { spot: 'bottom_right', monitor: 'pointer', edge: 24 } };
const samePlace = (one, other) => ['spot', 'monitor', 'edge'].every((key) => one[key] === other[key]);

const screenChange = (change) => localAsk('screen', { change });
const problemOf = ({ problem }) => problem && h('div', { key: 'screen problem', class: 'lines' }, failureLines(problem));

const styleLine = ({ settings }, set, choose) => choose('style', 'Who shows the boxes', BOX_STYLES[settings.style], [['system', null, 'System'], ['murmur', null, 'murmur']], settings.style,
  (style) => set(screenChange({ set: 'style', style }), 'Boxes changed'));
const progressLine = ({ settings }, set, choose) => choose('progress', 'Card with the progress', 'Shows each file on its way, its speed, the time that is left, and Stop.', ON_OFF, settings.progress,
  (on) => set(screenChange({ set: 'progress', on }), 'Progress of files changed'));
const pasteLine = ({ settings }, set) => chooseWith('paste', 'Paste where the cursor is', 'The key for paste also pastes. If this is off, press Ctrl+V after it (Cmd+V on a Mac).', ON_OFF, settings.paste !== false,
  (on) => set(screenChange({ set: 'paste', on }), 'Paste changed'));
const streamsLine = ({ settings }, set) => chooseWith('streams', 'Keys in a stream', 'When Moonlight shows another machine of yours, the keys of murmur work there.', ON_OFF, settings.streams !== false,
  (on) => set(screenChange({ set: 'streams', on }), 'Keys in a stream changed'));
const badgeLine = (local, set, choose) => choose('badge', 'Badge beside the pointer', 'Shows what you copied on another machine.', [['off', null, 'Off'], ['files', null, 'Files'], ['clips', null, 'Clips'], ['all', null, 'All']], local.cursor,
  (shows) => set(localAsk('cursor', { shows }), 'Badge changed'));

// A small picture of the screen. A press on one of its nine fields chooses that place. It
// is one stop for Tab, and the arrows go from one field to the next.
function screenPicture(name, current, choose) {
  const now = SPOTS.findIndex(([spot]) => spot === current);
  const step = (event) => {
    const [across, down] = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[event.key] || [0, 0];
    if (!across && !down) return;
    event.preventDefault();
    const [column, line] = [(now % 3) + across, Math.floor(now / 3) + down];
    if (column < 0 || column > 2 || line < 0 || line > 2) return;
    const [next] = SPOTS[line * 3 + column];
    choose(next);
    wantFocus(`${name}-${next}`);
  };
  return h('div', { class: 'screen-picture', role: 'radiogroup', 'aria-label': `${name}: place`, onkeydown: step }, SPOTS.map(([spot, title]) => h('button', {
    type: 'button', id: `${name}-${spot}`, role: 'radio', class: `spot ${spot.replace('_', ' ')}`, 'aria-checked': String(spot === current), 'aria-label': title, tabindex: spot === current ? 0 : -1, 'data-tip': blocked() || title, 'aria-disabled': blocked() ? 'true' : null, onclick: () => choose(spot),
  }, h('span', { class: 'spot-mark' }))));
}

function placeLines(part, name, { settings }, set) {
  const now = settings[part === 'progress' ? 'files' : 'boxes'];
  const change = (more) => {
    const place = { ...now, ...more };
    if (!samePlace(place, now) && !blocked()) set(screenChange({ set: 'place', part, place }), 'Place changed');
  };
  const edges = [[0, null, 'None'], [24, null, 'Small'], [80, null, 'Large']];
  // The command takes each number.
  if (!edges.some(([edge]) => edge === now.edge)) edges.push([now.edge, null, `${now.edge}`]);
  edges.push(['other', null, 'Other']);
  const typed = `distance-${part}`;
  const chose = (edge) => (edge === 'other' ? startEdit(typed, `${now.edge}`) : change({ edge }));
  return h('div', { key: `place ${part}`, class: 'lines' },
    word(name, 'medium'),
    part === 'boxes' && settings.style === 'system' && note("Your desktop places its own notifications. This counts for murmur's own boxes."),
    screenPicture(name, now.spot, (spot) => change({ spot })),
    h('span', { role: 'status' }, SPOTS.find(([spot]) => spot === now.spot)[1]),
    settingLine('Screen', 'Counts if the machine has several screens.', segmented(`${name}: screen`, [['pointer', null, 'Where I work'], ['main', null, 'Main']], now.monitor, (monitor) => change({ monitor }), blocked())),
    settingLine('Distance', 'How far it is from the edge.', segmented(`${name}: distance`, edges, now.edge, chose, blocked())),
    typedRow(typed, 'Distance in points', 'Write the number of points, such as 40.', (text) => wholeNumber(text, 65535), (edge) => change({ edge })));
}

const placesLines = (screen, set) => [
  placeLines('boxes', 'Notification boxes', screen, set),
  placeLines('progress', 'Progress of files', screen, set),
  settingLine('See it on the screen', 'Shows a sample at both places for a few seconds.', button('Test', () => set(localAsk('try_screen'), 'Samples shown'), { id: 'try-screen', 'aria-label': 'Test the places', blocked: blocked() })),
  !(samePlace(screen.settings.boxes, FIRST_PLACES.boxes) && samePlace(screen.settings.files, FIRST_PLACES.files))
    && settingLine('First places', 'Boxes at the top right, and the card at the bottom right.', button('Reset', () => set(screenChange({ set: 'reset' }), 'Places reset'), { id: 'reset-places', 'aria-label': 'Reset the places', blocked: blocked() })),
];

// On the page of a machine.
const screenLines = (local, set, choose) => [
  h('h3', { key: 'screen', class: 'medium' }, 'On its screen'),
  badgeLine(local, set, choose),
  local.screen && [problemOf(local.screen), progressLine(local.screen, set, choose), styleLine(local.screen, set, choose), placesLines(local.screen, set)],
];

// The controls of each line, here and in `afarPart`.
const chooseWith = (key, name, about, options, current, run) => settingLine(name, about, segmented(name, options, current, (value) => { if (value !== current && !blocked()) run(value); }, blocked()));
const pressWith = (key, name, label, run) => button(label, run, { id: `set-${key}`, 'aria-label': `${label}: ${name}`, blocked: blocked() });

const SCREEN_PARTS = {
  boxes: ({ screen }, set) => [problemOf(screen), styleLine(screen, set, chooseWith)],
  place: ({ screen }, set) => placesLines(screen, set),
  progress: (local, set) => [local.screen && progressLine(local.screen, set, chooseWith), badgeLine(local, set, chooseWith)],
  hotkeys: (local, set, edit) => hotkeyLines(local, set, pressWith, edit),
};

// One part of the settings of the machine that serves this page.
function ownPart(which) {
  const machine = machines().find((one) => one.is_this);
  if (!machine) return null;
  const id = hex(machine.id);
  const known = gaugesOf(id);
  const { settings, setFailure } = known;
  const failure = setFailure || (settings && settings.local_problem);
  if (failure) return h('div', { role: 'alert', class: 'lines' }, failureLines(failure), line(button('Try again', () => readSettings(id), { id: `own-again-${which}`, blocked: blocked() })));
  if (!settings) {
    if (!known.isLooking) readSettings(id);
    return note('Asking the machine');
  }
  const { local } = settings;
  if (!local || (!local.screen && ['boxes', 'place'].includes(which))) return note('The murmur that runs there does not know this yet. Update it.');
  const set = (change, done) => setThere(machine, change, done);
  return block({ key: which }, SCREEN_PARTS[which](local, set, (what, more) => openOverlay(afarEdit(machine, what, more))), known.said && (which === 'place' || which === 'hotkeys') && h('p', { key: 'said', class: 'text soft', role: 'status' }, known.said));
}
