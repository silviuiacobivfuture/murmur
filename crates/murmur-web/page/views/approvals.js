// Messages that wait for the Human's answer, as the Inbox shows them.

// As in the daemon: from here on agents have talked for long without the Human.
const MAX_HOPS = 16;

// The card that the Human has marked, and what it is about.
const markedCard = () => {
  const { activeElement: active } = document;
  return active.hasAttribute('data-card') ? active : null;
};
const markedEntry = () => {
  const card = markedCard();
  return card && inboxEntries().find((entry) => keyOf(entry) === card.getAttribute('data-card'));
};
// Until then no key answers, because a card was marked for the Human.
let restUntil = 0;

function isInSight(card) {
  const { top, bottom } = card.getBoundingClientRect();
  const area = card.closest('.scroll').getBoundingClientRect();
  return bottom > area.top + 40 && top < area.bottom - 40;
}

// A key only ever answers the message of the marked card, and only if that can be
// seen and nothing has just moved. For a command it goes to the button instead,
// so that one key never lets anything run. Returns whether the key was used.
function answerMarked(allow) {
  const card = markedCard();
  if (!card) return markFirst('approval') || markFirst('permission');
  const entry = markedEntry();
  if (!entry || isSettling() || !isSteady() || Date.now() < restUntil || !isInSight(card)) return true;
  const { room, what: { kind, item } } = entry;
  if (kind === 'approval') {
    if (!blocked() && !isAnswering(item)) decide(item, allow, room);
  } else if (isPermission(entry)) card.querySelector(`[data-answer="${allow ? 'yes' : 'no'}"]`).focus({ focusVisible: true });
  return true;
}

// Marks the first card of a kind, without answering anything.
function markFirst(kind) {
  const entry = blocking().find((one) => (isPermission(one) ? 'permission' : one.what.kind) === kind);
  const card = entry && document.getElementById(`card ${keyOf(entry)}`);
  if (!card) return false;
  restUntil = Date.now() + SETTLE;
  card.focus({ focusVisible: true });
  card.scrollIntoView({ block: 'nearest' });
  return true;
}

function openWaitingCard(first = blocking()[0]) {
  showInInbox(first);
  restUntil = Date.now() + SETTLE;
  if (first) wantFocus(`card ${keyOf(first)}`);
}

// Goes to what can be written or chosen in the marked card.
function writeInMarked() {
  const card = markedCard();
  if (inboxScript.made && inboxScript.made.enterMarked()) return true;
  const found = card && card.querySelector('input:not([disabled]), textarea:not([disabled])');
  if (!found) return false;
  found.focus({ focusVisible: true });
  return true;
}

// Longer messages are cut until the Human wants to see all of them.
const LONG_LINES = 7;
const isLong = (text) => text.split('\n', LONG_LINES + 1).reduce((sum, part) => sum + Math.max(1, Math.ceil(part.length / 45)), 0) > LONG_LINES;

function approvalCard(item, first, room = here.id) {
  const message = messageOf(item);
  const to = receiverOf(message);
  const time = item.timestamp.millis;
  const author = authorOf(item, message);
  // Who is who in another room is not known here.
  const here_ = (who, person = null) => lookOf(room === here.id || !who ? who : 'agent@', person);
  const party = (name, title, who, look, ...more) => h('div', { class: `line party ${look.paint}` },
    h('span', { class: 'faint party-name' }, name), grow(whoIcon(look), word(title, 'strong who-name'), who && placeMark(placeOfName(who, true, room) || address(who)), ...more));
  return block({ key: idOf(item.id), class: 'approval' },
    h('div', { class: 'line top' }, signPicture('message'), h('div', { class: 'lines grow' }, h('div', { class: 'line' },
      party('From', writerOf(item, room), author, here_(author, otherAuthor(item))),
      h('span', { class: 'faint', 'data-tip': exact(time) }, when(time))),
    party('To', titleOf(to, room), to, here_(to), message.team && faint(`through @${message.team}`)))),
    message.hops >= MAX_HOPS && h('div', { class: 'line top' }, icon('WARNING', 16, 'warn'),
      note(`Agents have exchanged ${message.hops} messages without you. Allow it only if they are still making progress.`)),
    messageSaid(idOf(item.id), message.text),
    message.attachments.map((file, index) => h('div', { key: `file ${index}`, class: 'line' }, icon('PAPERCLIP'),
      word(attachmentLine(file)), faint(oneLine(file.media_type, 60)))),
    reasonLines(item),
    approvalAnswer(item, message, first, room), whyItWaits(item, room));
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

function approvalAnswer(item, message, first, room) {
  const given = givenAnswer(idOf(item.id));
  if (given) {
    const machine = machineById(hex(message.machine));
    const until = machine && !machine.online
      ? `Waiting for ${machine.name} to be reachable` : 'Waiting for the other machine to confirm';
    return h('div', { key: 'given', class: 'line top' }, icon('CLOCK', 16), note(`${given.allow ? 'Allowed' : 'Denied'}. ${until}`));
  }
  const reason = blocked() || (isAnswering(item) ? 'Your answer is on its way' : null);
  const asks = authorOf(item, message);
  return [
    noteField(idOf(item.id), 'Add a note (optional): why not, or what to do instead'),
    h('div', { key: 'answer', class: 'line' }, answerButtons((allow) => decide(item, allow, room), reason),
      first && prefs.letters && !isTouch.matches && !isPhone() && h('span', { class: 'line faint key-hint' }, keys('J'), 'marks it, then', keys('A'), 'allows and', keys('D'), 'denies'),
      asks && [h('span', { class: 'grow' }), itsWork(room, asks)]),
  ];
}
