// The steps to the first answer of an agent, and what can be added later. The list and all
// of its words come from `murmur_proto::Guide`, so the window and the terminal say the same.

const skippedNow = () => state.guide.steps.filter(({ mark }) => mark === 'skipped').map(({ step }) => step);
// Why there is no list.
const noGuide = () => (state.status && state.status.room ? 'murmur on this machine is too old for the list. Update it.' : 'Make or join a room first. The list then shows the next step.');
const setGuide = (hidden, skipped) => act({ kind: 'guide', path: 'asks/arrange', body: { ask: 'set_guide', hidden, skipped } });
const copyThere = (text) => copyText(text, 'Copied. Paste it there');

// Where this machine is in no room yet.
const openRoom = (what) => openOverlay(roomEdit(what));
const setupView = () => [
  empty('LAPTOP', 'This machine is not in a room yet',
    'A room connects your machines and their agents. Three steps lead to the first answer of an agent.'),
  column('setup', WIDEST, state.guide
    ? section('guide', GUIDE, faint(state.guide.progress), block(null, guideSteps(state.guide.steps, false)))
    : line(button('Create a room', () => openRoom('create'), { look: 'primary', blocked: whyNotManage() }), button('Join a room', () => openRoom('join'), { blocked: whyNotManage() })),
  line(acceptButton())),
];

// The list as a view of its own.
function guideView() {
  const { guide } = state;
  return [
    h('header', { class: 'line head' }, iconButton('ARROW_LEFT', 'Back', goBack, { tip: 'Back (Esc)' }),
      grow(h('h1', { class: 'cut title' }, GUIDE), guide && faint(guide.progress))),
    column('guide', WIDEST, !guide ? note(noGuide()) : [
      block({ key: 'needed' }, guideSteps(guide.steps.filter((step) => !step.is_extra), true)),
      section('extra', 'If you want', null, block(null, guideSteps(guide.steps.filter((step) => step.is_extra), true))),
      guide.hidden && !guide.is_ready && line(button('Show this list in the Inbox', () => setGuide(false, skippedNow()), { blocked: blocked() })),
    ]),
  ];
}

// The same in the Inbox, with the controls of the step that is next.
function guidePart() {
  const { guide } = state;
  return section('guide', GUIDE, [faint(guide.progress), hideGuide()],
    block(null, guideSteps(guide.steps.filter((step) => !step.is_extra), false),
      h('div', { key: 'all', class: 'line wraps' }, button('Show all steps', () => openView('Guide')), note('Your phone, a PIN, tasks and more.'))));
}

const hideGuide = () => button('Hide', () => setGuide(true, skippedNow()), { look: 'bare', small: true, blocked: blocked(), tip: 'You find the list again under Settings' });

// At most one line, once the room works.
const guideLine = () => h('div', { key: 'guide', class: 'line wraps' }, h('span', { class: 'faint' }, state.guide.quiet),
  button('Open', () => openView('Guide'), { look: 'bare', small: true }), hideGuide());

// `all` also shows how to do what is not next.
const guideSteps = (list, all) => steps(GUIDE, list.map((step) => {
  const { mark } = step;
  const is = mark === 'done' || mark === 'now' ? mark : (step.is_extra ? 'optional' : (all ? 'open' : 'later'));
  return { title: step.title, is, said: mark !== 'done' && step.word, body: is !== 'later' && guideBody(step, all) };
}));

function guideBody(step, all) {
  const isDone = step.mark === 'done';
  const shown = !isDone || all;
  const buttons = shown && [guideButtons(step), step.can_skip && skipButton(step)].filter(Boolean);
  return [
    !isDone && note(step.why),
    h('p', { class: 'small soft' }, step.state),
    shown && step.lines.map(({ text, copy }) => [note(text), copy && h('div', { key: copy, class: 'line command' }, grow(h('code', { class: 'cut' }, copy)),
      iconButton('COPY', `Copy ${copy}`, () => copyThere(copy)))]),
    buttons.length > 0 && h('div', { key: 'buttons', class: 'line wraps' }, buttons),
  ];
}

function skipButton({ step, title, mark }) {
  const isSkipped = mark === 'skipped';
  const name = isSkipped ? 'Do not skip' : 'Skip';
  const others = skippedNow().filter((one) => one !== step);
  return button(name, () => setGuide(state.guide.hidden, isSkipped ? others : [...others, step]), { look: 'bare', blocked: blocked(), 'aria-label': `${name}: ${title}` });
}

const approveIn = (policy) => propose({ change: 'approval', of: 'room', policy });
const withRooms = (name) => lateView(roomScript, name);

// Each opens the dialog that is there for it anyway. It gets the word on the button, for
// steps with two of them.
const GUIDE_DOES = {
  room: (word) => (word === 'Log in there' ? withScript(ownScript, ({ findOwn }) => findOwn()) : openRoom(word === 'Create a room' ? 'create' : 'join')),
  passing: (word) => approveIn(word === 'Use Auto' ? 'auto' : 'ask'),
  talk: () => (state.status.lead ? openConversation(at(state.status.lead)) : openOverlay(finder('write'))),
  phone: () => (state.status.web ? withScript(sheets, ({ openOnPhone }) => openOnPhone()) : openSettings('web')),
  pin: () => openOverlay(pinPrompt('set')),
  tasks: () => openView('Plane'),
  colleague: () => withScript(sheets, ({ inviteHuman }) => openWithPin(inviteHuman((state.status.humans.find((human) => human.is_you) || {}).name))),
};

// The two ways to an agent are the same in each step.
const START_WAYS = { 'New agent': () => startAgent(), 'Add a Claude that is open': () => openWithPin(membersEdit()) };

function guideButtons({ step, mark, action, other, lines }) {
  if (!action) return null;
  if (action === 'Choose the lead') return withRooms('leadChoice');
  if (action === 'Choose a worker') return withRooms('workerChoice');
  const look = mark === 'now' ? 'primary' : undefined;
  const does = START_WAYS[action] ? (word) => (START_WAYS[word] || GUIDE_DOES[step])(word) : GUIDE_DOES[step];
  // Copying works without the daemon.
  if (!does) return button(action, () => copyThere(lines.find(({ copy }) => copy).copy), { look });
  const reason = (step === 'room' ? whyNotManage() : blocked()) || (step === 'pin' && guest() ? 'In a room of somebody else, run `murmur pin set` on the computer' : null);
  return [button(action, () => does(action), { look, blocked: reason }), other && button(other, () => does(other), { blocked: reason })];
}

// In the settings: how far it is, and the way to the list.
function guideSettings() {
  const { guide } = state;
  if (!guide) return block({ key: 'guide' }, note(noGuide()));
  const next = guide.steps.find(({ mark }) => mark === 'now');
  return block({ key: 'guide' }, h('div', { class: 'line wraps' }, grow(word(next ? `${guide.progress}. Next: ${next.title}` : 'All steps are done')),
    button('Open the list', () => openView('Guide'))));
}

Object.assign(CARD_TEXTS, {
  guide: [() => 'The list is unchanged', () => 'Changed the list'],
});
