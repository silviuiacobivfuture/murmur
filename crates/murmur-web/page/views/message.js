// One message: who wrote it, its text and files, and how far it got.

// Longer texts are cut until they are expanded.
const EXCERPT = 2500;
// More recipients than this are summed up by state.
const LISTED = 4;

// All that decides how a message looks. What was written never changes.
const messageSign = (who, { key, item, message, copies }) => [
  who, namesNow(), noPicture.size, when(item.timestamp.millis), item.cut, item.broken, talk.expanded.has(key), copies.map((copy) => `${copy.to} ${deliveryOf(copy)}`), blocked(),
  message.reply_to && log.items.has(idOf(message.reply_to)),
  openApprovals().filter((open) => copies.some((copy) => copy.key === idOf(open.id))).map((open) => [idOf(open.id), isAnswering(open)]),
].join('|');

function messageView(who, entry) {
  const { item, message } = entry;
  const author = authorOf(item, message);
  const actor = actorOf(who, item, author);
  // The Human's own messages stand out by their background and their name.
  return h('article', { key: entry.key, class: `message ${actor === 'human' ? 'mine' : ''}`, 'data-message': '', 'data-item': entry.key, tabindex: -1 },
    h('span', { class: `bar ${actor}` }),
    messageTitle(who, entry, author, actor),
    message.reply_to && quote(message.reply_to),
    messageBody(entry),
    message.attachments.map((file) => [h('div', { key: `file ${hex(file.hash)} ${file.name}`, class: 'line file' },
      icon('PAPERCLIP'),
      button('Save', () => saveFile(file), {
        icon: 'DOWNLOAD_SIMPLE', small: true, blocked: blocked(), 'aria-label': `Save ${oneLine(file.name, 80)}`,
      }),
      word(attachmentLine(file), '', attachmentLine(file))), filePicture(file, 'inside')]),
    messageStates(entry),
    messageQuestion(entry));
}

function messageTitle(who, entry, author, actor) {
  const { item, message } = entry;
  const time = item.timestamp.millis;
  const route = messageRoute(who, item, message, author);
  const human = otherAuthor(item);
  return h('div', { class: 'line message-title' },
    icon(ACTORS[actor], 16, actor),
    grow(h('h2', { class: 'cut strong', 'data-tip': author }, author ? titleOf(author) : human || 'You'), authorPlace(author, who),
      author && human && badge('USER', `of ${human}`, 'guest'), route && faint(route)),
    button('Reply', () => replyTo(who, entry), { icon: 'ARROW_BEND_UP_LEFT', look: 'bare', small: true, bareIcon: isTouch.matches, tip: 'Reply (R)' }),
    h('span', { class: 'faint', 'data-tip': exact(time) }, when(time)));
}

function replyTo(who, { item, message }) {
  const draft = draftFor(who);
  draft.reply = { id: item.id, start: oneLine(message.text, 80) };
  talk.drafts.set(who, draft);
  wantFocus('composer');
}

// With the keyboard: to the message that is marked, or else to the last.
function replyToMarked() {
  const all = sorted.byName.get(talk.selected) || [];
  const marked = document.activeElement.closest('[data-message]');
  const entry = marked ? all.find(({ key }) => key === marked.getAttribute('data-item')) : all.at(-1);
  if (!entry) return false;
  return replyTo(talk.selected, entry);
}

function messageRoute(who, item, message, author) {
  const to = receiverOf(message);
  // An answer to the Human is not addressed to the group.
  if (author && message.team && author === to) return null;
  if (message.team && !isGroup(who)) return `to @${message.team}`;
  if (author && !message.team && !isGroup(who) && who !== to) return `to ${nameIn(to)}`;
  return author ? null : `on ${item.machine}`;
}

function quote(answered) {
  const item = log.items.get(idOf(answered));
  const said = item && (item.event.message || item.event.answer || item.event.question);
  return h('div', { class: 'line quote' }, icon('ARROW_BEND_UP_LEFT', 14),
    faint(said ? oneLine(said.text, 120) : 'an earlier message'));
}

function messageBody({ key, item, message }) {
  if (!message.text.trim()) return null;
  const expanded = talk.expanded.has(key);
  const [body, cut] = expanded ? [message.text, false] : excerpt(message.text, EXCERPT);
  const toggle = () => {
    if (expanded) talk.expanded.delete(key);
    else talk.expanded.add(key);
    if (item.cut) loadWhole(key);
    draw();
  };
  return [
    h('p', { key: 'text', class: 'text' }, body),
    expanded && item.cut && note(item.broken ? 'The rest was not loaded.' : 'Loading the rest'),
    (cut || expanded || item.cut) && h('div', { key: 'whole', class: 'line' },
      button(expanded ? 'Show less' : 'Show the whole message', toggle, { small: true })),
  ];
}

function messageStates({ key, copies }) {
  const many = copies.length > LISTED;
  const each = !many || talk.expanded.has(key);
  const states = each
    ? copies.filter((copy) => copy.state).map((copy) => {
      const mark = look('delivery', deliveryOf(copy));
      return badge(mark.icon, copies.length === 1 ? mark.word : `${nameIn(copy.to)}: ${mark.word}`, mark.tone, `${copy.to}. ${mark.about}`);
    })
    : countBy(copies.filter((copy) => copy.state).map(deliveryOf)).map(([name, count]) => {
      const mark = look('delivery', name);
      return badge(mark.icon, `${count} ${mark.word.toLowerCase()}`, mark.tone, mark.about);
    });
  if (!states.length) return null;
  const toggle = () => {
    if (each) talk.expanded.delete(key);
    else talk.expanded.add(key);
    draw();
  };
  return h('div', { class: 'states' }, states,
    many && button(each ? 'Show totals' : 'Show each agent', toggle, { small: true, look: 'bare' }));
}

// The answer can be given where the message is read.
function messageQuestion({ copies }) {
  const open = openApprovals().filter((item) =>
    copies.some((copy) => copy.key === idOf(item.id)) && !isAnswering(item));
  if (!open.length) return null;
  return [reasonLines(open[0]), h('div', { key: 'question', class: 'line question' },
    answerButtons((allow) => open.forEach((item) => decide(item, allow))),
    faint('Not delivered until you answer'))];
}
