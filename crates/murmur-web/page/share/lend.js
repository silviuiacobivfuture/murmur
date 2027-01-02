// The yes to a wish: which agent, what the other person can do with it, and how long. It
// needs the murmur password, as each access does.

const CAN_WITH = {
  view: 'Sees what this agent writes, gets and asks.',
  answer: 'Also answers its questions, and allows or denies what it wants to do.',
  full: 'Also writes to it, and starts, stops and changes it.',
};

const ownAgents = () => machines().filter((machine) => !machine.is_foreign).flatMap((machine) => machine.agents.map((agent) => ({ agent, who: `${agent.name}@${machine.name}` })));

function riskOf(level, who, agent) {
  if (level === 'view') return ['What you share', [`${who} can read what ${agent} writes and gets from now on.`, `What ${who} read cannot be taken back.`]];
  const what = level === 'full' ? `${who} can tell it what to do.` : `If ${who} allows a command, it runs there.`;
  return ['This is a high risk', [`${agent} works with your user account on your computer. ${what}`, 'A command can read, change and delete your files, also outside the project.', 'What an agent did or sent cannot be taken back.']];
}

function lending(wish, room) {
  const who = personOf(wish.person);
  const asked = wish.millis ? [['asked', wish.millis, `${lengthOf(wish.millis)}, as ${who} asked`]] : [];
  const edit = wishForm({
    title: `Lend ${who} an agent`, room, agent: ownAgents().length === 1 ? ownAgents()[0].who : '', level: 'view', time: wish.millis ? 'asked' : 'open', trusted: new Set(), password: '',
    label: () => (edit.agent ? `Lend ${edit.agent}` : 'Lend'),
    missing: () => (!edit.agent ? 'Choose an agent first' : lacksLength(edit) ? NO_LENGTH : edit.password ? null : 'Enter your murmur password first'),
    body: () => lendBody(edit, wish, who, asked),
    send: () => {
      const { password } = edit;
      // It is held no longer than needed.
      edit.password = '';
      const body = { ask: 'lend', wish: wish.id, agent: address(edit.agent), level: edit.level, millis: timeIn(edit, asked), trusted: edit.level === 'full' ? [...edit.trusted] : [], password };
      sendWish(edit, wishAct('lend-agent', body, wish, room, { wish: idOf(wish.id), isSecret: true, patience: 60000 }));
    },
  });
  return edit;
}

function lendBody(edit, wish, who, asked) {
  const all = ownAgents();
  const keep = (danger) => (isOn) => (isOn ? edit.trusted.delete(danger) : edit.trusted.add(danger));
  const [title, lines] = riskOf(edit.level, who, edit.agent || 'The agent');
  const isGrave = edit.level !== 'view';
  return [
    h('div', { key: 'why', class: 'well' }, h('p', { class: 'small medium' }, `${who} needs it for:`), h('p', { class: 'wrapped' }, clean(wish.why))),
    choiceOf('Which agent?', 'radiogroup', all.map(({ agent, who: name }) => offerOf('radio', 'agent', name, edit.agent === name, () => { edit.agent = name; }, oneLine(agent.title, 80) || name, `${name} · ${look('agent', agent.status).word}`)),
      !all.length && note('You have no agent in this room.')),
    line(button('Start a new agent first', () => {
      closeOverlay();
      openView('Agents');
      addDone('Start an agent here. Then open the request in the Inbox again');
    }, { icon: 'PLUS' })),
    choiceOf(`What can ${who} do with it?`, 'radiogroup', LEVELS.map((level) => offerOf('radio', 'level', level, edit.level === level, () => { edit.level = level; }, LEVEL_NAMES[level], CAN_WITH[level]))),
    note(`${who} does not see your other agents.`),
    timesOf(edit, asked),
    edit.level === 'full' && choiceOf('These still ask you', 'group', Object.entries(ASKED).map(([danger, about]) => offerOf('checkbox', 'asks', danger, !edit.trusted.has(danger), keep(danger), ASKS[danger], about))),
    h('div', { key: 'warning', class: isGrave ? 'grave-about' : 'well calm-about', role: 'note' }, h('p', { class: 'line strong' }, icon(isGrave ? 'WARNING' : SIGN, 20, 'own'), title), lines.map((text) => h('p', { class: 'wrapped' }, text))),
    checkedField('lend-password', 'Your murmur password', edit.password, (value) => { edit.password = value; }, { type: 'password' }),
    !hasPassword() && note('You have no murmur password yet. Choose one in Settings, under Password.'),
  ];
}
