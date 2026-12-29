// The controls that several screens share, each with made-up contents. This runs
// inside the page: tests/gallery.mjs presses them, and a browser draws them. The
// window has the same in src/gallery.rs.

// In a scope of its own, since the page has names of its own.
globalThis.gallery = (() => {
  const shop = {
    said: [], purpose: 'Sell our coffee online, in three countries.', rules: '- No price changes without me.\n- Tests run before every release.', done: '',
    name: 'lead', roles: ['worker'], at: 'https://plane.example.com', key: '', asks: 'ask',
  };
  const noted = (what) => { shop.said.push(what); };

  // What the daemon decides, the page mirrors. This stands in for it.
  function wrongName(name) {
    if (!name) return { what: 'A name is needed', why: 'Others find the room by it.', instead: 'shop' };
    if (!isLabel(name)) return { what: 'This has signs that names cannot have', why: 'Names are lowercase letters, digits and hyphens.', instead: toLabel(name) || 'shop' };
    if (name === 'lead') return { what: '"lead" has a meaning already', why: 'It always means the agent that leads.', instead: 'api' };
    if (name === 'web') return { what: '"web" is taken', why: 'Another agent on desk has this name.', instead: 'web-2' };
    return null;
  }

  const FAILURE = { code: 'update.download', message: 'studio could not load the update', why: 'The download stopped after 12 of 31 MB.', fix: 'Check its connection, then try again.' };
  const MACHINES = [
    { name: 'desk', isThis: true, version: '0.4.0' },
    { name: 'laptop', version: '0.3.1', away: '2 days', waits: '2 messages wait', update: { is: 'later' } },
    { name: 'build-box', version: '0.3.1', waits: 'Rules of @shop wait', update: null },
    { name: 'station', version: '0.3.1', update: { is: 'running', share: 0.6, said: 'Loading, 19 of 31 MB' } },
    { name: 'studio', version: '0.3.0', update: { is: 'failed', failure: FAILURE } },
    { name: 'tablet', version: '0.3.1', human: 'Ann', update: null },
    { name: 'phone-lab', version: '0.3.1', human: 'Ann', update: { is: 'asked' } },
  ];

  const changeOfTeam = () => askChange({
    title: 'api@desk wants to change what needs your yes', on: 'desk',
    changes: [['@shop: Approvals between members', 'Ask', 'Auto']],
    why: 'We ask you about 40 messages a day.', isAgent: true,
    effects: { title: 'From then on, without asking you:', lines: ['api, web → review', 'api, review, the lead → web', 'web, review, the lead → api'] },
    rest: 'everybody outside @shop.', yes: 'Yes, change it', run: () => noted('yes'), no: { label: 'No', run: () => noted('no') },
  });
  const leaving = () => askChange({
    title: 'Leave the room shop?', on: 'desk',
    effects: { title: 'This is its last machine, so all of it is lost:', lines: ['3 agents and their messages', '12 files on the clipboard'] },
    typed: 'shop', typedName: 'the room', yes: 'Leave the room', isDanger: true, run: () => noted('left'),
  });

  const actions = () => actionMenu('shop-menu', 'More for @shop', [
    { name: 'Rename', about: 'Messages and tasks stay with it', icon: 'PENCIL_SIMPLE', run: () => noted('rename') },
    { name: 'Remove conversation', about: 'Messages stay until their time to be kept is over', icon: 'TRASH', run: () => {
      noted('removed');
      offerUndo('Conversation with @shop removed', () => noted('undone'), 'shop-menu');
    } },
    { name: 'Leave the room', about: '', icon: 'SIGN_IN', blocked: 'Only possible at desk', run: () => noted('never') },
  ]);

  const change = (name) => (value) => { shop[name] = value; };
  const PARTS = [
    ['about', 'CHAT_TEXT', 'About', () => h('div', { class: 'lines values' },
      valueRow('purpose', 'Purpose', shop.purpose, { about: 'Written by you', save: change('purpose'), hint: 'What this team is for' }),
      valueRow('done', 'Done means', shop.done, { none: 'Not written yet', save: change('done') }),
      valueRow('rules', 'Rules', shop.rules, {
        isLong: true, save: change('rules'), help: 'Every member reads them.', about: 'Written by api@desk, 10 min ago', back: { label: 'Put back', run: () => noted('back') },
      }))],
    ['members', 'USERS_THREE', 'Members', () => h('div', { class: 'lines values' },
      h('div', { class: 'line wraps' }, icon('LIGHTNING', 18, 'accent'), grow(word('Website', 'medium'), h('span', { class: 'faint' }, 'web@laptop')), roleChips(['worker', 'reviewer'])),
      h('div', { class: 'line wraps' }, icon('CHECK_CIRCLE', 18, 'good'), grow(word('API', 'medium'), h('span', { class: 'faint' }, 'api@desk')),
        roleChoice('roles-api', 'api@desk', ['worker', 'reviewer', 'tester'], shop.roles, (name, isOn) => {
          shop.roles = isOn ? [...shop.roles, name] : shop.roles.filter((role) => role !== name);
          draw();
        })))],
    ['name', 'PENCIL_SIMPLE', 'Name', () => checkedField('agent-name', 'Name of the agent', shop.name, change('name'), { wrong: wrongName(shop.name.trim()), help: 'It becomes its address, such as api@desk.' })],
    ['plane', 'CHECK_SQUARE', 'Tasks', () => steps('Connect Plane', [
      { title: 'Address', is: 'done', said: 'plane.example.com works, 1.4.1' },
      { title: 'Key', is: 'failed', said: 'Plane does not know this key', body: checkedField('plane-key', 'Key from Plane', shop.key, change('key'), { type: 'password', help: 'Made in Plane under Profile, API tokens. It stays on desk.' }) },
      { title: 'Accounts', is: 'later' },
      { title: 'Projects', is: 'later' },
    ])],
    ['versions', 'ARROWS_CLOCKWISE', 'Versions', () => versionList(MACHINES, '0.4.0', (what, machine) => noted(`${what} ${machine ? machine.name : ''}`.trim()))],
  ];

  const galleryView = () => [
    header('@shop', '', button('Change', () => openOverlay(changeOfTeam()), { id: 'ask' }), button('Leave', () => openOverlay(leaving()), { id: 'leave', look: 'danger' }), actions()),
    sections('team', '@shop', PARTS),
    undoLine(),
  ];

  return { shop, view: galleryView, changeOfTeam, leaving };
})();
