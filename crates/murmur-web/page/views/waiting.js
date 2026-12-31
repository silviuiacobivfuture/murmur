// The question whether a message may be delivered, and what the Human answers.

function decide(item, allow, room = here.id) {
  const message = messageOf(item);
  act({
    kind: 'decide', path: 'decide', room, body: { message: item.id, allow, note: (talk.notes.get(idOf(item.id)) || '').trim() },
    change: { change: 'decide', message: idOf(item.id), machine: hex(message.machine), allow, from: writerIn(item, room) },
  });
}

// What the sender told the Human about a message.
const reasonLines = ({ reason }) => (reason ? [reasonLine('Why', reason.why), reasonLine('Then', reason.next)] : null);

const reasonLine = (name, said) => (clean(said).trim()
  ? h('div', { key: name, class: 'line reason' }, h('span', { class: 'faint party-name' }, name), note(clean(said).trim()))
  : null);

function isAnswering(item) {
  const key = idOf(item.id);
  return Boolean(givenAnswer(key))
    || isPending((action) => action.kind === 'decide' && action.change.message === key);
}

function writerOf(item, room) {
  const author = authorOf(item, messageOf(item));
  const human = otherAuthor(item);
  return author ? `${titleOf(author, room)}${ofHuman(human)}` : human || `the Human on ${item.machine}`;
}

// The same with the machine, for a sentence.
function writerIn(item, room = here.id) {
  const author = authorOf(item, messageOf(item));
  return author ? `${nameIn(author, room)}${ofHuman(otherAuthor(item))}` : writerOf(item, room);
}

const answerButtons = (answer, reason = blocked()) => [
  button('Allow', () => answer(true), { icon: 'CHECK', look: 'primary', blocked: reason }),
  button('Deny', () => answer(false), { icon: 'X', look: 'danger', blocked: reason }),
];
