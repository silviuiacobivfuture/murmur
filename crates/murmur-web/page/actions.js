// What can be done from anywhere, in one list: the palette finds it by its name,
// the keys run it and the help lists them. A new action is one more row here, and
// one in the window's `actions.rs`, where the same names are in the same order.
//
// Each has a name, more words to find it by, an icon, the keys (or an empty text),
// what does it, and when it is offered. What needs the PIN asks for it itself.

const mayWork = () => !blocked() && Boolean(state.status && state.status.room);
const inTheRoom = (then) => withScript(lazy, (made) => openWithPin(then(made)));
const useTheme = (theme) => () => {
  prefs.theme = theme;
  savePrefs();
  applyTheme();
  draw();
};

const openSeekView = (text = null, part = 'find') => withScript(seekScript, ({ open }) => open(text, part));

const ACTIONS = [
  ['New message', 'write send', 'CHAT_TEXT', 'n alt+n', () => openOverlay(finder('write')), null],
  ['Open the router', 'chat find agent room who gets', 'TREE_STRUCTURE', '', () => openView('Router'), () => routerNow().state !== 'off'],
  ['New task', 'write work', 'CHECK_SQUARE', '', () => openExtra('sheet', 'new', null), () => mayWork() && Boolean(plane() && taskProjects().length)],
  ['Search messages, tasks and files', 'find text words look', 'MAGNIFYING_GLASS', 'alt+f', () => openSeekView(), null],
  ['See what was decided', 'history log audit past who allowed', 'CLOCK', '', () => openSeekView(null, 'past'), null],
  ['See who did what', 'tasks agents steps history by day', 'CHECK_SQUARE', '', () => openSeekView(null, 'did'), null],
  ['See what murmur did', 'log logs events error why gone reach connection', 'CLOCK', '', () => openLog(), () => !blocked()],
  ['Message all agents', 'everybody', 'USERS_THREE', '', () => openConversation(EVERYBODY), () => allAgents().length > 0],
  ['Go to what waits for you', 'answer allow deny', 'BELL_RINGING', 'o', () => openWaitingCard(), () => blocking().length > 0],
  ['New agent', 'start claude open run', 'PLUS', '', () => startAgent(), mayWork],
  ['Add agents', 'claude session member', 'ROBOT', '', () => inTheRoom(({ membersEdit }) => membersEdit()), mayWork],
  ['Move an agent to a room', 'drag another', 'ARROWS_LEFT_RIGHT', 'm', () => moveAgent(), () => mayWork()],
  ['New room', 'create', 'STACK', '', () => inTheRoom(({ roomEdit }) => roomEdit('create')), () => !whyNotManage()],
  ['Join a room', 'password', 'SIGN_IN', '', () => inTheRoom(({ roomEdit }) => roomEdit('join')), () => !whyNotManage()],
  ['Accept an invitation', 'code join', 'SIGN_IN', '', () => withScript(sheets, ({ acceptEdit }) => openWithPin(acceptEdit())), () => !blocked()],
  ['Open the page on a phone', 'device browser address code sign in', 'QR_CODE', '', () => withScript(sheets, ({ openOnPhone }) => openOnPhone()), mayWork],
  ['Share a text', 'clipboard copy paste phone link code', 'TEXT_T', '', () => withScript(ways, ({ openText: open }) => open()), mayWork],
  ['Share files', 'clipboard upload', 'PAPERCLIP', '', () => pickFiles(shareFiles), mayWork],
  ['Update every machine', 'version install', 'DOWNLOAD_SIMPLE', '', () => askUpdate([]), mayWork],
  ['Look for new versions', 'update', 'ARROWS_CLOCKWISE', '', () => act({ kind: 'update-check', path: 'asks/updates', body: { ask: 'check' } }), mayWork],
  ['Pause sounds', 'mute quiet silence notification hour', 'CLOCK', '', () => withScript(soundScript, ({ pauseSounds }) => pauseSounds()), () => !blocked()],
  ['Text for all agents', 'context rules instructions', 'FILE', '', () => openText('global'), mayWork],
  ['Connect Plane', 'tasks', 'PLUGS', '', () => openView('Plane'), () => mayWork() && !plane()],
  ['Password and machines', 'log in out login logout', 'LOCK', '', () => openPassword(), mayWork],
  ['Lock or unlock', 'pin', 'LOCK', 'l', () => toggleLock(), () => Boolean(state.status && state.status.pin_set)],
  ['Dismiss the shown problem', 'error', 'X', 'x', () => dismissProblem(), () => notices.problems.length + notices.warnings.length > 0],
  ['Connect again now', 'reconnect', 'PLUGS', 'alt+r', () => retryNow(), () => !isOnline()],
  ['Use the dark theme', 'colours', 'MOON', '', useTheme('dark'), () => prefs.theme !== 'dark'],
  ['Use the light theme', 'colours', 'SUN', '', useTheme('light'), () => prefs.theme !== 'light'],
  ['Help and keyboard shortcuts', 'help keys guide', 'KEYBOARD', '? f1', () => openOverlay({ kind: 'help' }), null],
].map(([name, words, glyph, keysOf, run, when]) => ({ name, words, glyph, keys: keysOf, run, when }));

const actionsNow = () => ACTIONS.filter(({ when: may }) => !may || may());
