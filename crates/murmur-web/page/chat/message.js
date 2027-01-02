// One message: its words and files, when it was written, and how far it got.

// Longer texts are cut until they are opened.
const EXCERPT = 2500;
// More recipients than this are summed up by state.
const LISTED = 4;

// All that decides how a message looks. What was written never changes.
const messageSign = (who, { key, item, message, copies }) => [
  who, namesNow(), state.status.lead && at(state.status.lead), isTouch.matches, noPicture.size, item.cut, item.broken, talk.expanded.has(key), copies.map((copy) => `${copy.to} ${deliveryOf(copy)} ${wasRemovedFirst(copy.key)}`), isGone(who), blocked(), isMenuOpen(`more ${key}`),
  message.reply_to && log.items.has(idOf(message.reply_to)), sorted.answered.has(key), isPhone(), hasTask(message) && openTasks().length,
  findNow(), talk.found === key, talk.busy.has(key), message.subagent && wayToSubagent({ message, copies }),
  state.status.room, Boolean(acrossOf(who, { key, item, message, copies })),
  openApprovals().filter((open) => copies.some((copy) => copy.key === idOf(open.id))).map((open) => [idOf(open.id), isAnswering(open)]),
].join('|');
const hasTask = ({ text }) => /[A-Z]-\d/.test(text);

function messageView(who, entry) {
  const { item, message, key } = entry;
  const author = authorOf(item, message);
  const actor = actorOf(who, item, author);
  const isMine = actor === 'human';
  const look = lookOfItem(item, author);
  const other = partnerOf(who, entry);
  const said = [
    message.reply_to && quote(message.reply_to),
    messageBody(entry),
    message.attachments.map((file, at) => fileView(file, () => openFileOf(who, entry, at))),
  ];
  return h('article', { key, class: `spoken ${look.paint} ${isMine ? 'mine' : ''} ${other ? 'between' : ''} ${talk.found === key ? 'found-one' : ''}`, 'data-message': '', 'data-item': key, tabindex: -1, 'aria-label': `${isMine ? 'You' : nameOfWriter(item, author)}, ${exact(item.timestamp.millis)}` },
    other ? h('div', { class: 'between-box' }, betweenHead(who, entry, other, author, look), said, messageFoot(who, entry), messageQuestion(entry)) : [
      messageTitle(who, entry, author, look),
      h('div', { class: 'bubble who-said' }, said),
      messageFoot(who, entry),
      messageQuestion(entry),
    ]);
}

const nameOfWriter = (item, author) => (author ? titleOf(author) : otherAuthor(item) || ownAuthor(item));

// Who wrote it, and to whom where it is not this one. What the Human wrote is at the right.
function messageTitle(who, entry, author, look) {
  const { item, message } = entry;
  const route = messageRoute(who, item, message, author);
  if (message.subagent) return h('div', { class: 'line message-title' }, icon('TREE_STRUCTURE', 16), word(`To its subagent ${subagentName(message.subagent)}`, 'small soft'));
  if (look.of === 'me' && !route && !item.by_guest) return null;
  return h('div', { class: 'line message-title' }, whoIcon(look),
    h('h2', { class: 'cut medium small who-name', 'data-tip': author }, nameOfWriter(item, author)), authorPlace(author, who),
    author && ownerMark(look), route && h('span', { class: 'line route' }, route));
}

const subagentName = ({ id, kind, task }) => oneLine([kind, task && `“${task}”`].filter(Boolean).join(' ') || id, 80);

function messageRoute(who, item, message, author) {
  const to = receiverOf(message);
  // An answer to the Human is not addressed to the group.
  if (author && message.team && author === to) return null;
  if (message.team && !isGroup(who)) return toMark(`@${message.team}`);
  if (author && !message.team && !isGroup(who) && who !== to) return toMark(to);
  return author || item.machine === thisMachine() ? null : faint(`on ${item.machine}`);
}
// The one who gets it has a look of its own.
const toMark = (to) => [faint('to'), whoMark(to, isGroup(to) ? to : nameIn(to))];

// Leads to the message that this one answers.
function quote(answered) {
  const key = idOf(answered);
  const item = log.items.get(key);
  const said = item && messageOf(asMessage(item));
  const author = said && authorOf(item, said);
  const look = said && lookOfItem(item, author);
  return h('button', { type: 'button', class: `line quote ${look ? look.paint : ''}`, 'data-tip': 'Go to this message', onclick: () => jumpTo(key) }, icon('ARROW_BEND_UP_LEFT', 14),
    look && whoIcon(look, 14), look && h('span', { class: 'cut small medium who-name' }, nameOfWriter(item, author)),
    faint(said ? oneLine(said.text, 120) || plural(said.attachments.length, 'file', 'files') : 'An earlier message'));
}

function messageBody({ key, item, message }) {
  if (!message.text.trim()) return null;
  const find = findNow();
  const expanded = talk.expanded.has(key);
  const [body, cut] = expanded ? [message.text, false] : excerpt(message.text, EXCERPT);
  const toggle = () => {
    if (expanded) talk.expanded.delete(key);
    else talk.expanded.add(key);
    if (item.cut) loadWhole(key);
    draw();
  };
  return [
    h('div', { key: 'text', class: 'said-text' }, paintText(body, find)),
    expanded && item.cut && note(item.broken ? 'The rest was not loaded.' : 'Loading the rest'),
    (cut || expanded || item.cut) && h('div', { key: 'whole', class: 'line' },
      button(expanded ? 'Show less' : 'Show the whole message', toggle, { small: true })),
  ];
}

// A picture is shown, and each file opens in the viewer.
// `more`: another button for it.
function fileView(file, open, more) {
  const name = oneLine(nameOfPart(file), 80);
  const picture = filePicture(file, 'inside');
  return [
    picture && h('button', { key: `see ${hex(file.hash)}`, type: 'button', class: 'see', 'aria-label': `Open the picture ${name}`, onclick: open }, picture),
    h('div', { key: `file ${hex(file.hash)} ${file.name}`, class: 'line file' },
      h('button', { key: 'open', type: 'button', class: 'line grow file-open', 'aria-label': `Open ${name}`, onclick: open }, icon(isTextPart(file) ? 'TEXT_T' : 'FILE', 18),
        h('span', { class: 'lines grow' }, word(name, 'medium', oneLine(file.name, 400)), faint(size(file.size)))), more,
      iconButton('DOWNLOAD_SIMPLE', `Save ${name}`, () => saveFile(file), { small: true, blocked: blocked() })),
  ];
}

// When it was, how far it got, and what can be done about that.
function messageFoot(who, entry) {
  const { key, item, copies } = entry;
  const many = copies.length > LISTED;
  const each = !many || talk.expanded.has(key);
  const marks = copies.filter((copy) => copy.state).map((copy) => [copy, markOfCopy(copy, entry)]);
  const states = each
    ? marks.map(([copy, mark]) => badge(mark.icon, copies.length === 1 ? mark.word : `${nameIn(copy.to)}: ${mark.word}`, mark.tone, `${copy.to}. ${mark.about}`))
    : countBy(marks.map(([, mark]) => mark.word)).map(([name, count]) => {
      const [, mark] = marks.find(([, one]) => one.word === name);
      return badge(mark.icon, `${count} ${name.toLowerCase()}`, mark.tone, mark.about);
    });
  const failed = marks.map(([, mark]) => mark).find((mark) => mark.tone === 'bad' || mark.explains);
  const toggle = () => {
    if (each) talk.expanded.delete(key);
    else talk.expanded.add(key);
    draw();
  };
  const time = h('time', { class: 'faint', 'data-tip': exact(item.timestamp.millis) }, clockOf(item.timestamp.millis));
  const acts = waysOn(entry);
  return [
    h('div', { key: 'foot', class: 'states foot' }, time, states, many && button(each ? 'Show totals' : 'Show each agent', toggle, { small: true, look: 'bare' }), !isTouch.matches && !isGone(who) && iconButton('ARROW_BEND_UP_LEFT', 'Reply', () => replyTo(who, entry), { small: true, tip: 'Reply (R)' }), moreOf(entry)),
    failed && h('p', { key: 'why', class: 'note small' }, failed.about),
    acts.length > 0 && h('div', { key: 'acts', class: 'states acts' }, acts),
  ];
}

// The answer to an agent's question can be given where the message is read.
function messageQuestion({ copies }) {
  const open = openApprovals().filter((item) =>
    copies.some((copy) => copy.key === idOf(item.id)) && !isAnswering(item));
  if (!open.length) return null;
  return [reasonLines(open[0]), h('div', { key: 'question', class: 'line question' },
    answerButtons((allow) => open.forEach((item) => decide(item, allow))),
    faint('Not delivered until you answer'))];
}
