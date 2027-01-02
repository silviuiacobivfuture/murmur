// Your accounts in Plane: which ones, and which one this room uses. Part of plane.js.

// Read anew whenever something about them may have changed.
async function loadAccounts(seen) {
  Object.assign(setup, { seen });
  let found = [];
  try {
    found = (await call('asks/plane', { ask: 'accounts' })).accounts;
  } catch (failure) {
    if (setup.seen === seen) Object.assign(setup, { failure });
  }
  if (setup.seen === seen) setup.accounts = found;
  draw();
}

// Something was done to an account.
const actOn = (kind, body, more) => act({ kind, path: 'asks/plane', body, ...more }).then(() => {
  setup.seen = null;
  draw();
});

function accountsPart() {
  const reason = blocked();
  return section('accounts', 'Your accounts', null,
    (setup.accounts || []).map((one) => {
      const { id, name, address: to, workspace, account, rooms: uses, here: isHere, machines: on, problem } = one;
      const named = (text, run, more) => button(text, run, { 'aria-label': `${text}: ${name}`, blocked: reason, ...more });
      return block({ key: id, 'aria-label': `Account ${name}` },
        h('div', { class: 'line wraps' }, grow(word(name, 'strong')), isHere && badge('CHECK', 'In this room', 'good')),
        note(`${to}/${workspace}, as ${oneLine(account.name, 60)}`),
        note(uses.length ? `Used in ${inWords(uses)}` : 'No room on this machine uses it'), note(`The key is on ${inWords(on) || 'no machine'}`),
        problem && h('div', { key: 'problem', class: 'notice bad', role: 'alert' }, failureLines(problem)),
        h('div', { class: 'line wraps' }, !isHere && named('Use in this room', () => (plane() ? openOverlay(useSheet(one)) : use(one))),
          named('New key', () => guideFor(one), { look: problem ? 'primary' : '' }), named('Rename', () => openOverlay(renameSheet(one))), named('Disconnect', () => openOverlay(disconnectSheet(one)), { look: 'danger' })));
    }),
    h('div', { key: 'add', class: 'line' }, button('Connect another account', () => guideFor(null), { icon: 'PLUS', blocked: reason })),
    note('An account can be on another server. A room uses one account, and all projects of the room are of that one.'));
}

const use = (one) => actOn('plane-use', { ask: 'use', account: one ? one.id : null }, { name: one && one.name });

const lostLine = (unsent) => (unsent ? [`${plural(unsent, 'change', 'changes')} that Plane does not have yet ${unsent === 1 ? 'is' : 'are'} lost.`] : []);

function useSheet(one) {
  const { address: to, workspace, unsent } = plane();
  const isSame = one && one.address === to && one.workspace === workspace;
  return askChange({
    title: one ? `Use ${one.name} in this room?` : 'Use no account in this room?', yes: one ? 'Use it' : 'Use none',
    effects: { title: 'From then on:', lines: [
      one ? 'The tasks of this room are those of that account.' : 'The agents of this room get no more tasks.',
      isSame || !one ? 'Its agents keep their projects.' : 'Its agents lose their projects, and you choose new ones.', ...lostLine(unsent),
    ] },
    rest: 'all tasks stay in Plane, as they are.', run: () => use(one),
  });
}

function renameSheet(one) {
  const sheet = { name: one.name };
  const save = () => {
    const name = sheet.name.trim();
    if (!isLabel(name)) return;
    closeOverlay();
    actOn('plane-name', { ask: 'rename', account: one.id, name }, { name });
  };
  return { kind: 'plane-name', isSheet: true, view: () => [
    overlayTitle(`Rename ${one.name}`),
    checkedField('plane-rename', 'The new name', sheet.name, (value) => { sheet.name = value; }, { wrong: isLabel(sheet.name.trim()) ? null : ofLabel, help: 'It is the same on all your machines.', onkeydown: (event) => { if (event.key === 'Enter') save(); } }),
    h('div', { class: 'line ends' }, button('Cancel', closeOverlay), button('Rename', save, { look: 'primary', blocked: blocked() || (isLabel(sheet.name.trim()) ? null : ofLabel.what) })),
  ] };
}

function disconnectSheet(one) {
  const { name, address: to, rooms: uses, here: isHere } = one;
  return askChange({
    title: `Disconnect ${name}?`, isDanger: true, yes: 'Disconnect',
    effects: { title: 'From then on:', lines: [
      'The key is deleted on all your machines. One that is off now deletes it once it is back.',
      ...(uses.length ? [`The agents in ${inWords(uses)} get no more tasks, and the list there is empty.`] : []), ...lostLine(isHere && plane() ? plane().unsent : 0),
    ] },
    rest: `all tasks stay in Plane, as they are. Agents keep their projects. Delete the key in Plane too: ${planePage(to, KEY_PAGE)}`,
    run: () => actOn('plane-off', { ask: 'disconnect', account: one.id }, { name }),
  });
}
