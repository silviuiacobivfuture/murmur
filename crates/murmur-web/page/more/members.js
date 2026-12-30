// Chooses which Claudes of this machine take part in the room, and who leads.
// The same as `overlays/members.rs` in the window.

const calledClaude = ({ agent, title }) => (agent ? agent.name : oneLine(title.trim(), 80) || 'Claude session without a name');

const aboutClaude = ({ agent, folder, is_open: isOpen }) => [
  oneLine(folder, 120), agent && `leaves ${agent.room}${agent.leads ? ', which is then without a lead' : ''}`, !isOpen && 'not open now',
].filter(Boolean).join(' · ');

// What the room still needs before its lead can give out work, or null.
function roomLacks() {
  const count = allAgents().length;
  if (!count) return 'a lead and a worker';
  if (!state.status.lead) return 'a lead';
  return count === 1 ? 'a worker' : null;
}

const membersEdit = () => ({ kind: 'members', asked: false, found: null, failure: null, taken: new Set(), lead: null, view: membersView, isSheet: true });

async function findClaudes(edit) {
  try {
    const { claudes, failure } = await call('asks/arrange', { ask: 'find_claudes' }, 60000);
    Object.assign(edit, { found: claudes, failure: failure || null });
  } catch (failure) {
    Object.assign(edit, { found: [], failure });
  }
  draw();
}

function membersView(edit) {
  // Not before it is shown, since the PIN may come first.
  if (!edit.asked) {
    edit.asked = true;
    findClaudes(edit);
  }
  const { found, taken, failure } = edit;
  const hasLead = Boolean(state.status.lead);
  const missing = (!taken.size && 'Choose at least one') || (taken.size > 1 && !hasLead && !edit.lead && 'Choose which one leads') || null;
  const reason = blocked() || missing;
  const submit = async () => {
    if (reason) return;
    state.overlay = null;
    // The first agent of a room leads it.
    const chosen = found.filter(({ claude_session: id }) => taken.has(id));
    chosen.sort((a, b) => (b.claude_session === edit.lead) - (a.claude_session === edit.lead));
    for (const claude of chosen) {
      await act({ kind: 'claude', name: calledClaude(claude), path: 'claude', body: { claude_session: claude.claude_session, title: claude.title || null, folder: claude.folder, switch: Boolean(claude.agent) } });
    }
    draw();
  };
  edit.submit = (command) => { if (command) submit(); };
  return [
    overlayTitle('Add agents to the room'),
    note('A room needs a lead, which gives out the work, and at least one worker. These are the Claude sessions of this machine.'),
    h('div', { key: 'claudes', class: 'scroll lines', role: 'group', 'aria-label': 'Claude sessions' },
      failure && h('div', { key: 'failure', role: 'alert' }, failureLines(failure)),
      !found && faint('Looking for Claude sessions'),
      found && !found.length && !failure && note('No Claude session is open on this machine now.'),
      (found || []).map((claude) => claudeRow(edit, claude, hasLead))),
    note('A session that is open already gets messages from its next prompt on. On your other machines, type /murmur in Claude Code.'),
    overlayButtons(button(taken.size ? `Add ${plural(taken.size, 'agent', 'agents')}` : 'Add', submit, { look: 'primary', blocked: reason })),
  ];
}

function claudeRow(edit, claude, hasLead) {
  const id = claude.claude_session;
  const isTaken = edit.taken.has(id);
  const name = calledClaude(claude);
  const lead = () => {
    edit.lead = id;
    draw();
  };
  return h('div', { key: id, class: 'line' }, row({ height: 44, selected: isTaken, 'aria-pressed': String(isTaken), name: [name, aboutClaude(claude)].join(', ') }, () => {
    if (!edit.taken.delete(id)) edit.taken.add(id);
    if (!edit.taken.has(edit.lead)) edit.lead = null;
    draw();
  }, icon(isTaken ? 'CHECK_SQUARE' : 'SQUARE', 18), h('span', { class: 'lines grow' }, word(name, 'medium'), faint(aboutClaude(claude)))),
  isTaken && !hasLead && (edit.lead === id ? badge('CROWN', 'Lead', 'good') : iconButton('CROWN', `Let ${name} lead`, lead)));
}

Object.assign(CARD_TEXTS, {
  claude: [({ name }) => `${name} was not added`, ({ name }) => `Added ${name}`],
});
