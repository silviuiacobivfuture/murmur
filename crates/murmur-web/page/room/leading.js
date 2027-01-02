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

// Why this one, and where it is.
function leadWords() {
  const { lead, roles: { leading, lead_change: change, lead_place: place } } = state.status;
  if (leading.state === 'away') return [leading.missing || 'murmur looks for another lead.'];
  const all = [change && change.words, place].filter(Boolean);
  if (all.length) return all;
  return [lead ? 'It leads since murmur chose it as the first one.' : 'murmur chooses a lead by itself.'];
}
const leadSettings = () => [
  // What to do comes first, also right after a yes for starts further below.
  leadCard(rolesNow()),
  block({ key: 'who leads' },
    h('div', { class: 'line wraps' }, grow(word('Lead', 'medium'), state.status.lead ? agentName(at(state.status.lead), { kind: 'strong', full: true }) : faint('Nobody'))),
    leadWords().map((text) => note(text)),
    note('A room always has one lead. murmur chooses it and its machine by itself, by how reliable your machines are. If the lead is gone for 3 minutes, another one takes over.')),
  block({ key: 'lead notes' }, leadNotesPart()),
  startSettings(),
];
