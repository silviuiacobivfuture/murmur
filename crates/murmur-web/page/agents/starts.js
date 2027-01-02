// How a start goes, and what can be done with an agent that runs or ended: start it
// again, show its window, stop it. Also the wishes of others for an agent here.

const stepOf = { asked: 0, opened: 1, running: 2, joined: 3 };
const startCalled = (info, machine) => (info.name ? `${info.name}@${machine}` : info.lead ? 'The new lead' : `An agent on ${machine}`);
const infoOf = ({ id, machine }) => {
  const found = machines().find(({ name }) => name === machine);
  return found && startsOf(found).now.find((one) => one.id === id);
};

// In a few words, for a list.
function startWords(info, machine) {
  if (info.failure) return ['WARNING_CIRCLE', 'bad', `Did not start: ${oneLine(info.failure.message, 120)}`];
  if (info.hint) return ['HAND_PALM', 'warn', oneLine(info.hint.message, 120)];
  return ['HOURGLASS', 'agent', {
    asked: info.window ? `${machine} opens a window` : `${machine} starts Claude`, opened: 'The window is open', running: 'Claude runs, and joins next', joined: 'It joined the room',
  }[info.step] || 'Starting'];
}

// The steps of one start, each with what is so now.
function startSteps(info, machine) {
  const titles = [['asked', `Asked ${machine}`], info.window && ['opened', 'Window open'], ['running', 'Claude runs'], ['joined', 'In the room']].filter(Boolean);
  const reached = stepOf[info.step] ?? 0;
  let isNext = true;
  return titles.map(([name, title]) => {
    if (stepOf[name] <= reached) return { title, is: 'done' };
    const is = !isNext ? 'later' : info.failure ? 'failed' : 'now';
    isNext = false;
    return { title, is, said: is === 'now' ? `for ${secondsOf(info.since)}` : is === 'failed' ? 'It stopped here' : null, body: is === 'now' && info.hint && h('div', { class: 'lines' }, h('p', { class: 'line warn' }, icon('HAND_PALM', 16, 'own'), h('span', null, sentence(info.hint.message))), note(sentence(info.hint.fix))) };
  });
}

const secondsOf = (since) => (now() - since < MINUTE ? `${Math.max(0, Math.round((now() - since) / 1000))} s` : span(since));
const sentence = (text) => {
  const said = oneLine(text, 300);
  return `${said.charAt(0).toUpperCase()}${said.slice(1)}${/[.!?]$/.test(said) ? '' : '.'}`;
};

// `begun` is { id, machine, at, again, title }. News of another machine take a moment.
function startingView(sheet) {
  const { begun } = sheet;
  const { machine } = begun;
  const info = infoOf(begun);
  // The seconds go on while somebody looks.
  clearTimeout(begun.timer);
  if (!info || (!info.failure && info.step !== 'joined')) begun.timer = setTimeout(draw, 1000);
  const isLost = !info && now() - begun.at > 15000;
  if (!info) {
    return [
      overlayTitle('Starting an agent'),
      isLost ? stateNote('HOURGLASS', `${machine} says nothing about it now`, 'The start may still go on. The agent then appears in Agents.') : stateNote('HOURGLASS', `Asked ${machine}`, 'It says in a moment how it goes.'),
      overlayButtons(),
    ];
  }
  const who = startCalled(info, machine);
  const isIn = info.step === 'joined';
  const open = () => openAgent(who);
  const retry = () => {
    sheet.begun = null;
    begun.again();
  };
  const change = sheet.place && (() => {
    Object.assign(sheet, { begun: null, failure: null });
    draw();
  });
  return [
    overlayTitle(isIn ? `${who} is in the room` : info.failure ? `${who} did not start` : `Starting ${who}`),
    h('div', { key: 'going', class: 'scroll start-form' },
      steps('How the start goes', startSteps(info, machine)),
      info.failure ? h('div', { key: 'failure', role: 'alert', class: 'lines' }, failureLines(info.failure))
        : !isIn && note('You can close this. The start goes on, and Agents shows it.')),
    h('div', { key: 'end', class: 'line ends' }, button('Close', closeOverlay, { id: 'confirm-cancel' }),
      info.failure && change && button('Change it', change),
      info.failure && begun.again && button('Try again', retry, { look: 'primary', blocked: blocked() }),
      isIn && info.name && button(`Open ${info.name}`, open, { look: 'primary' })),
  ];
}

const startSheet = (begun) => newAgent({ begun: { at: now(), ...begun }, machine: begun.machine });

// What this Human asked the owner of a machine for, and still wants to know about.
const askedFor = (machine) => (machine.is_foreign ? startsOf(machine).asked_for || [] : [])
  .filter(({ answer, name }) => answer !== 'yes' || !name || !machine.agents.some((agent) => agent.name === name));

// What became of a wish: a picture, its colour, and words.
function answerWords(answer, owner) {
  if (answer === 'yes') return ['CHECK_CIRCLE', 'good', `${owner} said yes`, 'The agent appears here when it is in the room.'];
  if (answer === 'no') return ['X_CIRCLE', '', `${owner} said no`, 'No agent starts. You can ask again.'];
  return ['HOURGLASS', '', `You asked ${owner} for an agent`, 'It waits for their answer for 24 hours.'];
}

function askedRow(machine, { id, name, since, answer }) {
  const [glyph, tone, title, help] = answerWords(answer, otherOf(machine));
  return h('div', { key: `asked ${id}`, class: 'lines wish', role: 'group', 'aria-label': title },
    h('div', { class: 'line top' }, icon(glyph, 18, tone), h('div', { class: 'lines grow' },
      h('p', { class: 'medium' }, title), h('p', { class: 'small soft' }, `${name ? `Name: ${name} · ` : ''}${when(since)}`), note(help))));
}

// What goes on, below its machine. An agent that joined is in the list itself.
function startRows(machine) {
  return startsOf(machine).now.filter(({ step }) => step !== 'joined').map((info) => (info.step === 'wished' ? wishRow(machine, info) : startRow(machine, info)))
    .concat(askedFor(machine).map((one) => askedRow(machine, one)));
}

function startRow(machine, info) {
  const [glyph, tone, words] = startWords(info, machine.name);
  const who = startCalled(info, machine.name);
  return row({ key: `start ${info.id}`, height: null, bleed: true, leads: true, class: 'row bleed start-row', name: `${who}: ${words}` }, () => openOverlay(startSheet({ id: info.id, machine: machine.name })),
    icon(glyph, 18, tone), h('span', { class: 'lines grow' }, word(who, 'medium'), h('span', { class: `small ${tone}` }, words)));
}

// Somebody else wants an agent on a machine of this Human.
function wishRow(machine, info) {
  const { by, why } = info.wish || { by: 'Somebody', why: '' };
  const no = () => askIn({ kind: 'start-no', by, body: { ask: 'answer', machine: machine.name, id: info.id, agent: null } });
  const yes = () => openNewAgent({ machine: machine.name, wish: info, name: info.name || '', isNamed: Boolean(info.name) });
  return h('div', { key: `wish ${info.id}`, class: 'lines wish', role: 'group', 'aria-label': `A wish of ${oneLine(by, 80)}` },
    h('div', { class: 'line top' }, icon('HAND_PALM', 18, 'warn'), h('div', { class: 'lines grow' },
      h('p', { class: 'medium' }, `${oneLine(by, 80)} asks for an agent on ${machine.name}`),
      h('p', { class: 'small soft' }, `${info.name ? `Name: ${info.name} · ` : ''}${when(info.since)}`),
      why && h('p', { class: 'text said-why' }, clean(why)))),
    h('div', { class: 'line wish-ends' }, button('Choose where', yes, { icon: 'FOLDER', blocked: blocked() }), button('Say no', no, { blocked: blocked() })));
}

// Asks for something about an agent, and shows the steps if it began to start.
const askIn = (action) => act({ path: 'asks/start', patience: START_PATIENCE, ...action });

function startAgain(who, isHidden = false) {
  const { agent, machine } = address(who);
  const again = () => askIn({ kind: 'start-again', who, body: { ask: 'again', agent: { agent, machine }, ...(isHidden && { window: false }) }, after: ({ id }) => openOverlay(startSheet({ id, machine, again })) });
  return again();
}

function showWindow(who) {
  const { agent, machine } = address(who);
  return askIn({ kind: 'start-show', who, body: { ask: 'show', agent: { agent, machine } } });
}

function stopAgent(who) {
  const { agent, machine } = address(who);
  openOverlay(askChange({
    title: `Stop ${who}?`, yes: 'Stop it', isDanger: true, on: machine,
    effects: { title: 'What it does now is interrupted.', lines: ['Its conversation stays, and you can start it again.', 'Messages wait until then.'] },
    run: () => askIn({ kind: 'start-stop', who, body: { ask: 'stop', agent: { agent, machine } } }),
  }));
}

Object.assign(CARD_TEXTS, {
  'start-again': [({ who }) => `${who} was not started`, ({ who }) => `Starting ${who}`],
  'start-show': [({ who }) => `The window of ${who} did not open`, ({ who }) => `Opening the window of ${who}`],
  'start-stop': [({ who }) => `${who} was not stopped`, ({ who }) => `Stopped ${who}`],
  'start-no': [() => 'Your answer did not count', ({ by }) => `You said no to ${oneLine(by, 80)}`],
  tell: [({ to }) => `Your message to ${to} was not sent. Your text is kept`, ({ to }) => `Sent to ${to}`],
});

// How the Claude of an agent runs, and what helps. For its page.
function runsPart(who) {
  const { machine, agent } = agentAt(who);
  if (machine.is_foreign || !machine.online) return null;
  const known = startsOf(machine).agents.find((one) => one.agent === agent.name);
  if (agent.status === 'offline') {
    return setting('Claude', 'It ended. Its conversation is kept.', [button('Start again', () => startAgain(who), { key: 'again', icon: 'ARROWS_CLOCKWISE', blocked: blocked() }),
      button('Start in the background', () => startAgain(who, true), { key: 'hidden', icon: 'ROBOT', tip: 'Without a window. You can open it later.', blocked: blocked() })]);
  }
  if (!known) return setting('Claude', 'You started it yourself, in a terminal.');
  return setting('Claude', known.window ? `It has a window on ${machine.name}.` : 'It runs in the background, without a window.', [
    !known.window && button('Show its window', () => showWindow(who), { key: 'show', icon: 'DESKTOP', blocked: blocked() }),
    button('Stop', () => stopAgent(who), { key: 'stop', look: 'danger', blocked: blocked() })]);
}
