// Who leads the agents of a room.

// Who leads, why it changed, and what the leads wrote down for the next one.
const leadNotes = { room: null, all: null, failure: null };
async function readLeadNotes() {
  const { id } = here;
  let found;
  try {
    found = { all: (await call('asks/room', { ask: 'lead_notes', from: 'user', text: null })).notes, failure: null };
  } catch (failure) {
    found = { all: null, failure };
  }
  Object.assign(leadNotes, { room: id, ...found });
  draw();
}
function leadNotesPart() {
  const { all, failure } = leadNotes.room === here.id ? leadNotes : {};
  return [
    h('div', { key: 'notes', class: 'line wraps' }, grow(word('Notes for the next lead', 'medium')), button(all ? 'Read them again' : 'Show the notes', readLeadNotes, { icon: 'FILE', blocked: blocked() })),
    failure && h('div', { key: 'notes failure', role: 'alert' }, failureLines(failure)),
    !all && note('The lead writes down here what the next one needs. They stay in the room if the lead is gone.'),
    all && !all.length && note('No lead wrote notes yet.'),
    (all || []).map(({ by, at: time, text }, index) => h('div', { key: `note ${index}`, class: 'lines' }, h('p', { class: 'small soft' }, `${at(by)} · ${when(time)}`), h('p', { class: 'text' }, clean(text)))),
  ];
}

function leadWords() {
  const { lead, roles: { leading, lead_change: change } } = state.status;
  if (leading.missing) return leading.missing;
  if (leading.removed) return 'You removed the last lead. Nobody gives out work here now.';
  if (change) return change.words;
  return lead ? 'You chose it, or it was the first agent here.' : 'The first agent of this room becomes the lead.';
}
const leadSettings = () => [
  // What to do comes first, also right after a yes for starts further below.
  leadCard(rolesNow()),
  !state.status.lead && rolesNow().leading.state === 'none' && !guest() && block({ key: 'first lead' }, line(button('Start a new lead', () => startLead(), { icon: 'ROBOT', look: 'primary', blocked: blocked() }))),
  block({ key: 'who leads' },
    h('div', { class: 'line wraps' }, grow(word('Lead', 'medium'), state.status.lead ? agentName(at(state.status.lead), { kind: 'strong', full: true }) : faint('Nobody')), guest() ? null : chooseLead(state.status.lead ? 'Change' : 'Choose the lead', 'Choose the lead')),
    note(leadWords()),
    note('If the lead is gone for 3 minutes, another one takes over by itself, on any of your machines. When the old one comes back, it does not lead any more.')),
  block({ key: 'lead notes' }, leadNotesPart()),
  startSettings(),
];
