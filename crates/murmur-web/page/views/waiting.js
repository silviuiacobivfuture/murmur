// The question whether a message may be delivered. It is on every page, since
// agents stand still until it is answered.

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

// What is asked, and beside it what can be done. The title wraps, because it holds
// the names that the answer depends on.
const askNotice = (key, name, title, about, ...actions) => h('section', { key, class: 'notice warn', 'aria-label': name },
  h('div', { class: 'line top asking' }, icon('BELL_RINGING', 18, 'warn'), h('div', { class: 'lines grow' }, h('h2', { class: 'strong' }, title), about), line(...actions)));

// What waits, above every page but the one that lists it. Small screens
// have only a line for it. Takeovers are apart from it and end soon, so they are on every page.
const waitingBar = () => [standInLine(), takeoverBar(), state.view !== 'Home' && (isNarrow() ? waitingLine() : versionsBar() || permissionBar() || oldestBar())];

function askBar(key, name, title, about, label = 'Answer') {
  const more = waitingIn('Home') - 1;
  return askNotice(key, name, title, about && note(oneLine(about, 300)),
    button(more > 0 ? `${label}, ${more} more` : label, openWaitingCard, { look: 'primary', tip: 'O' }));
}

// Before all else, because it holds up the rest.
function versionsBar() {
  const [first] = blocking();
  return first && first.what.kind === 'versions' && h('section', { key: 'versions bar', class: 'notice versions', 'aria-label': 'Different versions' },
    h('div', { class: 'line' }, icon('ARROWS_CLOCKWISE', 18, 'update'), word(versionsTitle(first.what.versions), 'strong grow'), button('Look at it', openWaitingCard, { look: 'primary', tip: 'O' })));
}

function dialogBar(item) {
  if (!item) return null;
  const { questions, permission } = askOf(item);
  return askBar(`dialog ${idOf(item.id)}`, permission ? 'Permission' : 'Question', `${nameIn(dialogFrom(item))} ${dialogAsks(askOf(item))}`,
    permission ? permission.detail : questions[0].text, permission ? 'Look at it' : 'Answer');
}

// First, because it is denied if nobody answers for 10 minutes.
const permissionBar = () => dialogBar(openDialogs().find((item) => askOf(item).permission));

// The oldest open question about a message in the room that is shown.
function oldestBar() {
  const [item, ...more] = openApprovals().filter((other) => !isAnswering(other));
  if (!item) return questionBar();
  const message = messageOf(item);
  const to = receiverOf(message);
  const question = `Allow ${writerIn(item)} to message ${nameIn(to)}?`;
  return askNotice(`waiting ${idOf(item.id)}`, 'Approval', question,
    [note(oneLine(message.text, 300).trim() || '(no text)'), reasonLines(item), faint('Not delivered until you answer')],
    button(more.length ? `${more.length} more` : 'Details', openWaitingCard, { look: 'bare', tip: 'O' }), answerButtons((allow) => decide(item, allow)));
}

// The oldest question of an agent, once no message waits.
function questionBar() {
  const [item, ...more] = openQuestions();
  if (!item) {
    const [change] = state.status.changes || [];
    return dialogBar(openDialogs()[0]) || (change && askBar(`change ${idOf(change.id)}`, 'Change', wisherIn(change), change.why, 'Look at it')) || (isLeaderless() ? askBar('leaderless', 'Lead', 'The lead is away',
      'Nobody leads your agents. You decide whether to wait, choose another or start a new one.', 'Choose') : null);
  }
  const { from, text } = item.event.question;
  return askNotice(`asked ${idOf(item.id)}`, 'Question', `${nameIn(askerOf(item))} asks you`, note(oneLine(text, 300)),
    button(more.length ? `Answer, ${more.length} more` : 'Answer', openWaitingCard, { look: 'primary', tip: 'O' }));
}

const answerButtons = (answer, reason = blocked()) => [
  button('Allow', () => answer(true), { icon: 'CHECK', look: 'primary', blocked: reason }),
  button('Deny', () => answer(false), { icon: 'X', look: 'danger', blocked: reason }),
];
