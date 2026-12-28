// Messages that wait for the Human's answer, as Home shows them.

// As in the daemon: from here on agents have talked for long without the Human.
const MAX_HOPS = 16;

// The first message that waits for an answer, in any session.
const nextApproval = () => {
  const next = blocking().find(({ what }) => what.kind === 'approval' && !isAnswering(what.item));
  return next && next.what.item;
};
const sessionOfItem = (item) => (blocking().find(({ what }) => what.item === item) || { session: here.id }).session;

// Returns whether the key was used.
function approvalKey(key) {
  const item = nextApproval();
  if (!item || !isOnline() || !['a', 'd'].includes(key.toLowerCase())) return false;
  decide(item, key.toLowerCase() === 'a', sessionOfItem(item));
  return true;
}

// Longer messages are cut until the Human wants to see all of them.
const LONG_LINES = 7;
const isLong = (text) => text.split('\n', LONG_LINES + 1).reduce((sum, part) => sum + Math.max(1, Math.ceil(part.length / 45)), 0) > LONG_LINES;

function approvalCard(item, first, session = here.id) {
  const message = messageOf(item);
  const to = receiverOf(message);
  const time = item.timestamp.millis;
  const party = (name, title, about, ...more) => h('div', { class: 'line party' },
    h('span', { class: 'faint party-name' }, name), grow(word(title, 'strong'), about && faint(about), ...more));
  return card({ key: idOf(item.id), class: 'approval' },
    h('div', { class: 'line' },
      party('From', writerOf(item, session), authorOf(item, message)),
      h('span', { class: 'faint', 'data-tip': exact(time) }, when(time))),
    party('To', titleOf(to, session), to, message.team && faint(`through @${message.team}`)),
    message.hops >= MAX_HOPS && h('div', { class: 'line top' }, icon('WARNING', 16, 'warn'),
      note(`Agents have exchanged ${message.hops} messages without you. Allow it only if they are still making progress.`)),
    messageSaid(idOf(item.id), message.text),
    message.attachments.map((file, index) => h('div', { key: `file ${index}`, class: 'line' }, icon('PAPERCLIP'),
      word(attachmentLine(file)), faint(oneLine(file.media_type, 60)))),
    reasonLines(item),
    approvalAnswer(item, message, first, session));
}

function messageSaid(key, text) {
  const isCut = isLong(text) && !unfolded.whole.has(key);
  const toggle = () => {
    if (isCut) unfolded.whole.add(key);
    else unfolded.whole.delete(key);
    draw();
  };
  return [h('div', { key: 'said', class: 'well said', 'aria-label': 'The message' },
    h('p', { class: `text ${isCut ? 'cut-text' : ''}` }, clean(text).trim() ? text : '(no text)')),
  isLong(text) && h('div', { key: 'whole', class: 'line' }, button(isCut ? 'Show the whole message' : 'Show less', toggle, { small: true }))];
}

function approvalAnswer(item, message, first, session) {
  const given = givenAnswer(idOf(item.id));
  if (given) {
    const machine = machineById(hex(message.machine));
    const until = machine && !machine.online
      ? `Waiting for ${machine.name} to be reachable` : 'Waiting for the other machine to confirm';
    return h('div', { key: 'given', class: 'line top' }, icon('CLOCK', 16), note(`${given.allow ? 'Allowed' : 'Denied'}. ${until}`));
  }
  const reason = blocked() || (isAnswering(item) ? 'Your answer is on its way' : null);
  return [
    noteField(idOf(item.id), 'Add a note (optional): why not, or what to do instead'),
    h('div', { key: 'answer', class: 'line' }, answerButtons((allow) => decide(item, allow, session), reason),
      first && !isTouch.matches && !isPhone() && faint('Press A to allow or D to deny')),
  ];
}
