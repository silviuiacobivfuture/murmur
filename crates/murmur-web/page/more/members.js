// Chooses which Claudes of your machines take part in the room, and who leads.
// The same as `overlays/members.rs` in the window.

const calledClaude = ({ agent, title }) => (agent ? agent.name : oneLine(title.trim(), 80) || 'Claude session without a name');

const aboutClaude = ({ agent, folder, is_open: isOpen }) => [
  oneLine(folder, 120), agent && `leaves ${agent.room}${agent.leads ? ', which is then without a lead' : ''}`, !isOpen && 'not open now',
].filter(Boolean).join(' · ');

// `only`: the name of the one machine whose Claude sessions are shown.
const membersEdit = (only = null) => ({ kind: 'members', only, groups: null, taken: new Set(), lead: null, view: membersView, isSheet: true });

// Another machine did not get the yes for this, or the PIN changed since.
const needsYes = (failure) => failure && ['control.not_allowed', 'proof.paused'].includes(failure.code);

// Has the machine of a group carry out a request.
const thereBody = ({ machine }, change) => ({ ask: 'do', machine, change });

async function findClaudes(group) {
  try {
    const reply = group.isThis
      ? await call('asks/arrange', { ask: 'find_claudes' }, 60000)
      : (await call('asks/control', thereBody(group, { request: 'arrange', ask: 'find_claudes' }), 80000)).answer;
    Object.assign(group, { found: reply.claudes, failure: reply.failure || null });
  } catch (failure) {
    Object.assign(group, { found: [], failure });
  }
  draw();
}

// Each own machine that is there, this one first.
function lookForClaudes(edit) {
  const own = ownMachines().filter(({ name, online }) => online && (!edit.only || name === edit.only));
  own.sort((a, b) => b.is_this - a.is_this);
  edit.groups = own.map(({ name, is_this: isThis }) => ({ machine: name, isThis, found: null, failure: null }));
  edit.groups.forEach(findClaudes);
}

async function addClaudes({ groups, taken, lead }) {
  const all = groups.flatMap((group) => (group.found || []).map((claude) => ({ group, claude })));
  const chosen = all.filter(({ claude }) => taken.has(claude.claude_session));
  // The first agent of a room leads it.
  chosen.sort((a, b) => (b.claude.claude_session === lead) - (a.claude.claude_session === lead));
  for (const { group, claude } of chosen) {
    const body = { claude_session: claude.claude_session, title: claude.title || null, folder: claude.folder, switch: Boolean(claude.agent) };
    const action = group.isThis ? { path: 'claude', body }
      : { path: 'asks/control', patience: 80000, body: thereBody(group, { request: 'enable_agent', name: null, ...body }) };
    await act({ kind: 'claude', name: calledClaude(claude), ...action });
  }
  draw();
}

function membersView(edit) {
  // Not before it is shown, since the PIN may come first.
  if (!edit.groups) lookForClaudes(edit);
  const { groups, taken } = edit;
  const hasLead = Boolean(state.status.lead);
  const missing = (!taken.size && 'Choose at least one') || (taken.size > 1 && !hasLead && !edit.lead && 'Choose which one leads') || null;
  const reason = blocked() || missing;
  const submit = () => {
    if (reason) return;
    state.overlay = null;
    addClaudes(edit);
  };
  edit.submit = (command) => { if (command) submit(); };
  return [
    overlayTitle('Add agents to the room'),
    note(`A room needs a lead, which gives out the work, and at least one worker. These are the Claude sessions of ${edit.only || 'your machines'}.`),
    h('div', { key: 'claudes', class: 'scroll lines', role: 'group', 'aria-label': 'Claude sessions' }, groups.map((group) => claudeGroup(edit, group, hasLead))),
    note('A session that is open already gets messages from its next prompt on. You can also type /murmur in it.'),
    // None may be open, and then this is the way on.
    line(button('New agent', () => startAgent(edit.only ? { machine: edit.only } : {}), { icon: 'PLUS', blocked: blocked() })),
    overlayButtons(button(taken.size ? `Add ${plural(taken.size, 'agent', 'agents')}` : 'Add', submit, { look: 'primary', blocked: reason })),
  ];
}

function claudeGroup(edit, group, hasLead) {
  const { machine, isThis, found, failure } = group;
  const again = () => {
    Object.assign(group, { found: null, failure: null });
    findClaudes(group);
  };
  const title = h('div', { class: 'line member-head' }, word(machine, 'medium'), isThis && faint('This machine'));
  if (needsYes(failure)) {
    return h('div', { key: machine, class: 'lines claudes' }, title, note('It does not show its sessions to your other machines yet.'),
      line(button('Allow it', () => openPermit(machine, 'control', again), { icon: 'HAND_PALM', 'aria-label': `Allow it on ${machine}` })));
  }
  return h('div', { key: machine, class: 'lines claudes' }, title,
    failure && h('div', { key: 'failure', role: 'alert' }, failureLines(failure)),
    !found && faint('Looking for Claude sessions'),
    found && !found.length && !failure && note('No Claude session is open there now.'),
    (found || []).map((claude) => claudeRow(edit, claude, hasLead)));
}

function claudeRow(edit, claude, hasLead) {
  const id = claude.claude_session;
  const isTaken = edit.taken.has(id);
  const name = calledClaude(claude);
  const lead = () => {
    edit.lead = id;
    draw();
  };
  return h('div', { key: id, class: 'line' }, row({ height: null, class: `row member-row ${isTaken ? 'selected' : ''}`, selected: isTaken, 'aria-pressed': String(isTaken), name: [name, aboutClaude(claude)].join(', ') }, () => {
    if (!edit.taken.delete(id)) edit.taken.add(id);
    if (!edit.taken.has(edit.lead)) edit.lead = null;
    draw();
  }, icon(isTaken ? 'CHECK_SQUARE' : 'SQUARE', 18), h('span', { class: 'lines grow' }, word(name, 'medium'), h('span', { class: 'small soft two-lines' }, aboutClaude(claude)))),
  isTaken && !hasLead && (edit.lead === id ? badge('CROWN', 'Lead', 'lead') : iconButton('CROWN', `Let ${name} lead`, lead)));
}

Object.assign(CARD_TEXTS, {
  claude: [({ name }) => `${name} was not added`, ({ name }) => `Added ${name}`],
});
