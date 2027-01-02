// Each type of notification, and whether it shows a pop-up and plays a sound.

// As `SoundKind` in murmur-proto: a group of types, its usual sound and its title.
const SOUND_KINDS = [
  ['needs', 'call', 'An agent needs you'],
  ['people', 'call', 'Another person needs you'],
  ['trouble', 'problem', 'Something went wrong'],
  ['answers', 'message', 'An agent answered you'],
  ['machines', 'soft', 'A machine is away or needs care'],
  ['done', null, 'Work is done'],
  ['files', null, 'New files and versions'],
];
const SOUND_NAMES = [[null, 'No sound'], ['call', 'Call'], ['message', 'Message'], ['done', 'Done'], ['problem', 'Problem'], ['soft', 'Soft']];

// As `NewsKind` in murmur-proto, with the same order and words: its name, its group, its
// title, what it is about, and what it has: `popup`, `sound` or `both`. One is one line, so
// that a test can read them.
const NEWS = [
  ['message', 'needs', 'A message needs your yes', 'An agent wants to write to another agent.', 'both'],
  ['question', 'needs', 'An agent asks you', 'It waits for your answer.', 'both'],
  ['permission', 'needs', 'Claude asks for a permission', 'Or it asks you to choose something.', 'both'],
  ['change', 'needs', 'An agent wants to change something', 'Roles, settings, texts or a typed command.', 'both'],
  ['task', 'needs', 'A task needs you', 'It waits for your yes or your answer.', 'sound'],
  ['sign_in', 'needs', 'A device signed in on the page', 'Somebody typed the password of murmur there.', 'both'],
  ['limit', 'needs', 'A limit is reached, or a rule ends', 'You set both. An agent waits, or asks you again.', 'both'],
  ['person', 'people', 'Another person needs you', 'Messages, wishes and questions of other people in your rooms.', 'both'],
  ['shared_message', 'people', 'A message waits in a shared room', 'Somebody gave you access to their agents. It waits for a yes there.', 'both'],
  ['shared_question', 'people', 'An agent asks in a shared room', 'It is an agent of the person who gave you access.', 'both'],
  ['shared_permission', 'people', 'Claude asks in a shared room', 'For a permission or a choice, for an agent of somebody else.', 'both'],
  ['access', 'people', 'Access to a room began or ended', 'Somebody gave you access to their agents, or it ended.', 'both'],
  ['stopped', 'trouble', 'An agent stopped', 'It ended with an error, or went offline while it worked.', 'sound'],
  ['stuck', 'trouble', 'A task is stuck', 'Nobody works on it, or its agent is away.', 'sound'],
  ['leaderless', 'trouble', 'A room has no lead', 'murmur can start none, and needs you.', 'both'],
  ['not_sent', 'trouble', 'A file failed', 'It was not sent or not received.', 'both'],
  ['problem', 'trouble', 'murmur has a problem', 'Something in murmur did not work.', 'both'],
  ['answer', 'answers', 'An agent answered you', 'The answer to a message that you wrote.', 'both'],
  ['offline', 'machines', 'A machine went offline', 'One of your machines cannot be reached.', 'sound'],
  ['disk_full', 'machines', 'A disk is almost full', '', 'both'],
  ['too_hot', 'machines', 'A machine is too hot', 'It says which part, how hot it is, and its limit.', 'both'],
  ['memory_short', 'machines', 'A machine has little memory left', '', 'both'],
  ['page_moved', 'machines', 'The web page moved', 'Another machine serves it now.', 'popup'],
  ['turn_ended', 'done', 'An agent ended its turn', '', 'sound'],
  ['task_done', 'done', 'A task is finished', '', 'sound'],
  ['received', 'files', 'A file arrived', 'Also a paste from another machine.', 'both'],
  ['sent', 'files', 'A file was sent', '', 'popup'],
  ['paste', 'files', 'A paste can go on', 'It was interrupted, and the rest can come now.', 'popup'],
  ['version', 'files', 'There is a new version of murmur', '', 'sound'],
];

const soundWord = (sound) => (SOUND_NAMES.find(([value]) => value === sound) || [0, oneLine(String(sound), 20)])[1];

function popupSwitch(news, title, isOn) {
  const change = (event) => {
    const on = event.target.checked;
    setSounds({ set: 'popup', news, on }, `${title}: pop-up ${on ? 'on' : 'off'}`);
    // It shows what is set, and not what was asked for.
    draw();
  };
  return h('label', { class: 'line permission' }, h('input', { type: 'checkbox', role: 'switch', id: `popup-${news}`, checked: isOn, disabled: Boolean(blocked()), 'aria-label': `${title}: pop-up`, onchange: change }), word('Pop-up'));
}

function newsRow({ types = {}, hidden = [] }, groupSound, usual, [news, , title, about, has]) {
  const sound = Object.hasOwn(types, news) ? types[news] : groupSound;
  const options = SOUND_NAMES.map(([value, name]) => [value, name, value === usual ? 'As murmur comes.' : '']);
  return setting(title, about, h('div', { class: 'news-ends' },
    has !== 'sound' && popupSwitch(news, title, !hidden.includes(news)),
    has !== 'popup' && sound && iconButton('BELL_RINGING', `Play the sound of: ${title}`, () => hearSound(sound), { blocked: prefs.volume ? null : 'The volume of this page is 0' }),
    has !== 'popup' && menuButton(`sound-${news}`, `${title}: ${soundWord(sound)}`, soundWord(sound), options, sound,
      (next) => { if (next !== sound) setSounds({ set: 'type', news, sound: next }, `${title}: ${soundWord(next)}`); })));
}

function newsGroup({ settings }, [kind, usual, title]) {
  const { chosen, hidden = [] } = settings;
  const all = NEWS.filter(([, group]) => group === kind);
  const shown = all.filter(([, , , , has]) => has !== 'sound');
  const words = (on) => `${title}: all pop-ups ${on ? 'on' : 'off'}`;
  const turn = (on) => button(on ? 'All on' : 'All off', () => setSounds({ set: 'popups', kind, on }, words(on)), {
    'aria-label': words(on),
    blocked: blocked() || (shown.every(([news]) => hidden.includes(news) !== on) ? `All its pop-ups are ${on ? 'on' : 'off'}` : null),
  });
  return h('section', { key: kind, class: 'news-group', 'aria-label': title },
    // One type says all by itself.
    all.length > 1 && h('div', { class: 'line news-head' }, h('h3', { class: 'grow' }, title), shown.length > 1 && [turn(true), turn(false)]),
    all.map((one) => newsRow(settings, Object.hasOwn(chosen, kind) ? chosen[kind] : usual, usual, one)));
}

const newsLines = (known) => [
  state.status.popups === 'off' && note(`Pop-ups are off on ${thisMachine()}`),
  !known.settings.on && note('Sounds are off on all your machines'),
  SOUND_KINDS.map((kind) => newsGroup(known, kind)),
];
