// The question whether a message may be delivered. It is on every page, since
// agents stand still until it is answered.

function decide(item, allow) {
  const message = messageOf(item);
  act({
    kind: 'decide', path: 'decide', body: { message: item.id, allow, note: (talk.notes.get(idOf(item.id)) || '').trim() },
    change: { change: 'decide', message: idOf(item.id), machine: hex(message.machine), allow, from: writerOf(item) },
  });
}

// What the sender told the Human about a message.
const reasonLines = ({ reason }) => (reason ? [reasonLine('Why', reason.why), reasonLine('Then', reason.next)] : null);

const reasonLine = (name, said) => (clean(said).trim()
  ? h('div', { key: name, class: 'line top reason' }, h('span', { class: 'faint party-name' }, name), note(clean(said).trim()))
  : null);

function isAnswering(item) {
  const key = idOf(item.id);
  return Boolean(waitingAnswer(key))
    || isPending((action) => action.kind === 'decide' && action.change.message === key);
}

function writerOf(item) {
  const author = authorOf(item, messageOf(item));
  const human = otherAuthor(item);
  return author ? `${titleOf(author)}${ofHuman(human)}` : human || `the Human on ${item.machine}`;
}

// The oldest open question, above every page but the one that lists them all.
function waitingBar() {
  if (state.view === 'Approvals') return null;
  const [item, ...more] = openApprovals().filter((other) => !isAnswering(other));
  if (!item) return questionBar();
  const message = messageOf(item);
  const to = receiverOf(message);
  const question = `Allow ${writerOf(item)} on ${item.machine} to message ${titleOf(to)} on ${address(to).machine}?`;
  return h('section', { key: `waiting ${idOf(item.id)}`, class: 'notice warn', 'aria-label': 'Approval' },
    h('div', { class: 'line notice-line' }, icon('BELL_RINGING', 18, 'warn'), h('h2', { class: 'cut strong', 'data-tip': question }, question)),
    note(oneLine(message.text, 300).trim() || '(no text)'),
    reasonLines(item),
    h('div', { class: 'line' }, answerButtons((allow) => decide(item, allow)),
      grow(faint('Not delivered until you answer')),
      button(more.length ? `${more.length} more` : 'Details', () => openView('Approvals'), { look: 'bare' })));
}

// The oldest question of an agent, once no message waits.
function questionBar() {
  const [item, ...more] = openQuestions();
  if (!item) return null;
  const { from, text } = item.event.question;
  return h('section', { key: `asked ${idOf(item.id)}`, class: 'notice warn', 'aria-label': 'Question' },
    h('div', { class: 'line notice-line' }, icon('BELL_RINGING', 18, 'warn'), h('h2', { class: 'strong' }, `${from}@${item.machine} asks you`)),
    note(oneLine(text, 300)),
    line(button(more.length ? `Answer, ${more.length} more` : 'Answer', () => openView('Approvals'), { look: 'primary' })));
}

const answerButtons = (answer, reason = blocked()) => [
  button('Allow', () => answer(true), { icon: 'CHECK', look: 'primary', blocked: reason }),
  button('Deny', () => answer(false), { icon: 'X', look: 'danger', blocked: reason }),
];
