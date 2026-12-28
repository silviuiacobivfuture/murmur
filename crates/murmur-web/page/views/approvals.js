// Messages that wait for the Human's answer.

// As in the daemon: from here on agents have talked for long without the Human.
const MAX_HOPS = 16;

const nextApproval = () => openApprovals().find((item) => !isAnswering(item));

function approvalsView() {
  const items = openApprovals();
  const questions = openQuestions();
  const cards = [rolesNow().leading.state !== 'waiting' && orchestratorCard(rolesNow()), ...dialogCards()].filter(Boolean);
  const count = questions.length + waitingCards();
  const asked = count ? plural(count, 'question', 'questions') : '';
  const waiting = ['', '1 message is waiting for you'][items.length] ?? `${items.length} messages are waiting for you`;
  const about = [waiting, asked].filter(Boolean).join(', and ');
  const next = nextApproval();
  return [
    header('Approvals', about),
    items.length || questions.length || cards.length
      ? column('approvals', WIDEST, cards, questions.map(questionCard), items.map((item) => approvalCard(item, item === next)),
        items.length > 0 && note("To stop being asked, set the receiving agent's policy to Auto under Settings. Messages from your other agents then reach it at once, and can start work before you have read them."))
      : empty('SHIELD_CHECK', 'Nothing needs your approval',
        "Messages between agents wait here if the receiving agent's policy is Ask, whichever machine it is on, and so do questions from your agents. You can change policies under Settings."),
  ];
}

// Returns whether the key was used.
function approvalKey(key) {
  const item = nextApproval();
  if (!item || !isOnline() || !['a', 'd'].includes(key.toLowerCase())) return false;
  decide(item, key.toLowerCase() === 'a');
  return true;
}

function approvalCard(item, first) {
  const message = messageOf(item);
  const to = receiverOf(message);
  const time = item.timestamp.millis;
  const party = (name, title, about, ...more) => h('div', { class: 'line party' },
    h('span', { class: 'faint party-name' }, name), grow(word(title, 'strong'), about && faint(about), ...more));
  return card({ key: idOf(item.id), class: 'approval' },
    h('div', { class: 'line' },
      party('From', writerOf(item), authorOf(item, message)),
      h('span', { class: 'faint', 'data-tip': exact(time) }, when(time))),
    party('To', titleOf(to), to, message.team && faint(`through @${message.team}`)),
    message.hops >= MAX_HOPS && h('div', { class: 'line top' }, icon('WARNING', 16, 'warn'),
      note(`Agents have exchanged ${message.hops} messages without you. Allow it only if they are still making progress.`)),
    h('div', { class: 'well said', tabindex: 0, 'aria-label': 'The message' },
      h('p', { class: 'text' }, clean(message.text).trim() ? message.text : '(no text)')),
    message.attachments.map((file, index) => h('div', { key: `file ${index}`, class: 'line' }, icon('PAPERCLIP'),
      word(attachmentLine(file)), faint(oneLine(file.media_type, 60)))),
    reasonLines(item),
    approvalAnswer(item, message, first));
}

function approvalAnswer(item, message, first) {
  const given = waitingAnswer(idOf(item.id));
  if (given) {
    const machine = machineById(hex(message.machine));
    const until = machine && !machine.online
      ? `Waiting for ${machine.name} to be reachable` : 'Waiting for the other machine to confirm';
    return h('div', { key: 'given', class: 'line top' }, icon('CLOCK', 16), note(`${given.allow ? 'Allowed' : 'Denied'}. ${until}`));
  }
  const reason = blocked() || (isAnswering(item) ? 'Your answer is on its way' : null);
  return [
    noteField(idOf(item.id), 'Add a note (optional): why not, or what to do instead'),
    h('div', { key: 'answer', class: 'line' }, answerButtons((allow) => decide(item, allow), reason),
      first && !isTouch.matches && faint('Press A to allow or D to deny')),
  ];
}
