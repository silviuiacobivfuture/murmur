// What agents ask the Human, with the answers they offer.

const openQuestions = () => (state.status ? state.status.questions : []).filter((item) => item.event.question);

const askerOf = (item) => currentAddress(hex(item.id.author),
  { agent: item.event.question.from, machine: item.machine });

function answerQuestion(item, text, session) {
  act({
    kind: 'answer', path: 'send', session, key: idOf(item.id), agent: askerOf(item),
    body: { to: askerOf(item), text, reply_to: item.id, files: [], together: false },
  });
}

function questionCard(item, session = here.id) {
  const { text, why, options } = item.event.question;
  const key = idOf(item.id);
  const from = askerOf(item);
  const time = item.timestamp.millis;
  const written = talk.notes.get(key) || '';
  const sending = isPending((action) => action.kind === 'answer' && action.key === key);
  const reason = blocked() || (sending ? 'It is being sent' : null) || (inbox.given.has(key) ? 'You answered it' : null);
  const send = () => {
    if (written.trim() && !reason) answerQuestion(item, written.trim(), session);
  };
  return card({ key, class: 'approval', 'aria-label': `${titleOf(from, session)} asks you` },
    h('div', { class: 'line' }, icon('BELL_RINGING', 20, 'warn'),
      grow(word(`${titleOf(from, session)} asks you`, 'strong'), faint(from)),
      h('span', { class: 'faint', 'data-tip': exact(time) }, when(time))),
    h('p', { class: 'text' }, text),
    reasonLine('Why', why),
    options.length > 0 && h('div', { key: 'options', class: 'states' }, options.map((option, index) =>
      button(oneLine(option, 200), () => answerQuestion(item, option, session), { key: `option ${index}`, blocked: reason }))),
    h('div', { key: 'answer', class: 'line' },
      noteField(key, 'Write another answer', send),
      button('Answer', send, { look: 'primary', blocked: reason || (written.trim() ? null : 'Write an answer first') })));
}

// What the Human adds to a decision, or answers to a question.
const noteField = (key, hint, submit) => field(`note ${key}`, hint, talk.notes.get(key) || '', (text) => {
  if (text) talk.notes.set(key, text);
  else talk.notes.delete(key);
}, {
  onkeydown: (event) => {
    if (!submit || event.key !== 'Enter' || event.isComposing) return;
    event.preventDefault();
    submit();
  },
});

// Forgets what was written about something that is settled, in any session.
function dropNotes(status) {
  settleDialogs(status);
  if (!inbox.items) return;
  const open = new Set([...[...status.approvals, ...status.questions].map((item) => idOf(item.id)), ...inbox.items.map(keyOf)]);
  for (const key of notes.keys()) if (!open.has(key)) notes.delete(key);
}
