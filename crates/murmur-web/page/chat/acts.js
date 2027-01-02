// What can be done with a message: answer it, copy it, take it back, change it while it
// waits, and send it again when it failed.

CARD_TEXTS.takeback = [() => 'Your message was not taken back', () => 'Taken back. The agent does not get it'];
CARD_TEXTS.again = [() => 'Your message was not sent again', (action, reply) => (reply.length === 1 ? sentText(at(reply[0].to), reply) : `Sent again to ${plural(reply.length, 'agent', 'agents')}`)];
CARD_TEXTS.through = [({ agent }) => `${agent} did not get your message`, ({ agent }) => `Sent to ${agent}, which passes it on`];

const isOwn = ({ item, message }) => message.from === 'user' && !otherAuthor(item);
const isTaken = (copy) => Boolean(copy.taken);
const waitingCopies = (entry) => (isOwn(entry) ? entry.copies.filter((copy) => copy.state && !FINAL.includes(copy.state) && !isTaken(copy)) : []);
const failedCopies = (entry) => (isOwn(entry) ? entry.copies.filter((copy) => isTaken(copy) || ['expired', 'rejected'].includes(copy.state)) : []);
const idsOf = (copies) => copies.map(({ key }) => {
  const [author, sequence] = key.split('.');
  return { author: author.match(/../g).map((byte) => parseInt(byte, 16)), sequence: Number(sequence) };
});

// Its state in words. For a subagent they are others, because it can end.
function markOfCopy(copy, entry) {
  const { subagent } = entry.message;
  if (copy.state === 'rejected' && !isTaken(copy) && wasRemovedFirst(copy.key)) return REMOVED_FIRST;
  if (subagent && !isTaken(copy)) return markOfAside(copy.state);
  if (sorted.answered.has(copy.key) && copy.state === 'delivered') return { icon: 'ARROW_BEND_UP_LEFT', word: 'Answered', tone: 'plain', about: 'The agent answered it' };
  return look('delivery', deliveryOf(copy));
}

const SUBAGENT_WAITS = { icon: 'HOURGLASS', word: 'Waits for its next tool use', tone: 'plain', about: 'A subagent reads a message when it has used a tool.' };
const SUBAGENT_MARKS = {
  queued: SUBAGENT_WAITS, received: SUBAGENT_WAITS, ready: SUBAGENT_WAITS,
  delivered: { icon: 'CHECKS', word: 'Delivered', tone: 'plain', about: 'The subagent has it' },
  rejected: { icon: 'PROHIBIT', word: 'Not possible there', tone: 'bad', about: 'This needs a newer murmur on its machine.' },
  expired: { icon: 'WARNING_CIRCLE', word: 'It ended before this arrived', tone: 'bad', about: 'Its agent can still pass it on.' },
};

const markOfAside = (state) => SUBAGENT_MARKS[state] || SUBAGENT_MARKS.queued;

// Whether a text for a subagent that ended can go through its agent.
const wayToSubagent = ({ message, copies: [copy] }) => (copy.state === 'expired' && !isTaken(copy) && message.subagent.id ? agentAt(copy.to) && copy.to : null);

// The words below a message.
function waysOn(entry) {
  const { key } = entry;
  const reason = blocked() || (talk.busy.has(key) ? 'It is on its way' : null);
  const way = (name, run, glyph) => button(name, run, { key: name, icon: glyph, small: true, blocked: reason });
  const through = entry.message.subagent && isOwn(entry) && wayToSubagent(entry);
  if (through) return [way(`Send through ${nameIn(through)}`, () => sendThrough(entry, through), 'ARROWS_CLOCKWISE')];
  const isOver = isGone(talk.selected);
  if (waitingCopies(entry).length) return [!isOver && !entry.message.subagent && way('Edit', () => editMessage(entry)), way('Take back', () => takeBack(entry))].filter(Boolean);
  if (failedCopies(entry).length && !isOver && !entry.message.subagent) return [way('Edit', () => editMessage(entry)), way('Send again', () => sendAgain(entry), 'ARROWS_CLOCKWISE')];
  return [];
}

// All of them, for a hand that has no keys and for one that has no mouse. To an agent
// that was removed nothing can be sent.
const NEEDS_AGENT = ['Reply', 'Edit', 'Send again'];
const moreOf = (entry, across = acrossOf(talk.selected, entry)) => actionMenu(`more ${entry.key}`, 'More for this message', [
  { name: 'Reply', about: isTouch.matches ? '' : 'R', icon: 'ARROW_BEND_UP_LEFT', run: () => replyTo(talk.selected, entry) },
  { name: 'Copy', about: isTouch.matches ? '' : 'Y', icon: 'COPY', run: () => copyMessage(entry), blocked: entry.message.text.trim() ? null : 'It has no text' },
  ...(waitingCopies(entry).length || failedCopies(entry).length) && !entry.message.subagent ? [{ name: 'Edit', about: isTouch.matches ? '' : 'E', icon: 'PENCIL_SIMPLE', run: () => editMessage(entry), blocked: blocked() }] : [],
  ...waitingCopies(entry).length ? [{ name: 'Take back', about: 'Its agent does not get it', icon: 'X', run: () => takeBack(entry), blocked: blocked() }] : [],
  ...failedCopies(entry).length && !entry.message.subagent ? [{ name: 'Send again', about: '', icon: 'ARROWS_CLOCKWISE', run: () => sendAgain(entry), blocked: blocked() }] : [],
  ...across ? [{ name: acrossWords(across), about: '', icon: 'CHAT_TEXT', run: () => seeAcross(across) }] : [],
].filter(({ name }) => !isGone(talk.selected) || !NEEDS_AGENT.includes(name)));

function replyTo(who, { item, message }) {
  const draft = draftFor(who);
  const author = authorOf(item, message);
  draft.reply = { id: item.id, name: nameOfWriter(item, author), whose: lookOfItem(item, author), start: oneLine(message.text, 80) || plural(message.attachments.length, 'file', 'files') };
  draft.edit = null;
  talk.names = null;
  talk.drafts.set(who, draft);
  wantFocus('composer');
}

// A long text is loaded first, so that all of it is copied.
async function wholeText({ key, item }) {
  if (item.cut) await loadWhole(key);
  const known = log.items.get(key);
  return known.cut ? null : messageOf(asMessage(known)).text;
}

async function copyMessage(entry) {
  if (!entry.item.cut) return copyText(entry.message.text, 'Copied the message');
  if (await wholeText(entry) === null) return null;
  // Browsers let a page copy only right after a press.
  addDone('All of it is loaded now. Copy it once more');
  return draw();
}

function during(entry, action) {
  talk.busy.add(entry.key);
  return act(action).finally(() => {
    talk.busy.delete(entry.key);
    draw();
  });
}

const takeBack = (entry) => during(entry, { kind: 'takeback', path: 'takeback', body: { messages: idsOf(waitingCopies(entry)) } });
const sendAgain = (entry) => during(entry, { kind: 'again', path: 'again', body: { messages: idsOf(failedCopies(entry)) } });
const sendThrough = ({ key, message }, agent) => during({ key }, { kind: 'through', agent, path: 'tell', body: { agent: address(agent), subagent: message.subagent.id, text: message.text, through: true } });

// The text goes into the field, and what was there comes back afterwards.
async function editMessage(entry) {
  const who = talk.selected;
  const text = await wholeText(entry);
  if (text === null) return;
  const draft = draftFor(who);
  const copies = waitingCopies(entry).length ? waitingCopies(entry) : failedCopies(entry);
  const before = draft.edit ? draft.edit.before : draft.text;
  talk.names = null;
  Object.assign(draft, { text, reply: null, edit: { messages: idsOf(copies), before, files: entry.message.attachments.length } });
  talk.drafts.set(who, draft);
  wantFocus('composer');
}

// With the keyboard: the message that is marked, or else the last that fits.
function markedMessage(fits = () => true) {
  const all = entriesOf(talk.selected);
  const marked = document.activeElement.closest('[data-message]');
  const entry = marked ? all.find(({ key }) => key === marked.getAttribute('data-item')) : all.findLast(fits);
  return entry && fits(entry) ? entry : null;
}

const canChange = (entry) => !entry.message.subagent && waitingCopies(entry).length + failedCopies(entry).length > 0;
const MARKED = {
  reply: [undefined, (entry) => replyTo(talk.selected, entry)],
  copy: [({ message }) => Boolean(message.text.trim()), copyMessage],
  edit: [canChange, editMessage],
  more: [undefined, ({ key }) => {
    const found = document.getElementById(`more ${key}`);
    if (found) found.click();
  }],
};
function withMarked(what) {
  if (['reply', 'edit'].includes(what) && cannotWrite(talk.selected)) return true;
  const [fits, run] = MARKED[what];
  const entry = !blocked() && markedMessage(fits);
  if (!entry) return false;
  run(entry);
  return true;
}
