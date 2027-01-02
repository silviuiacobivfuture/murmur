// What waits in a borrowed room, as the guest sees it: with buttons if they may answer, and
// with who decides if they may not. Each card says for whom it is.

// With `who`, for that agent: one that was lent has a level of its own.
const levelFor = (one, who) => ((who && agentsOfShared(one).find((found) => found.who === who)?.agent.loan) || one.level);
const mayAnswer = (one, who = null) => levelAt(levelFor(one, who)) >= levelAt('answer');
const mayWrite = (one, who = null) => levelFor(one, who) === 'full';
const agentOfItem = (kind, item) => (kind === 'approval' ? receiverIn(messageOf(item)) : kind === 'dialog' ? dialogFrom(item) : askerOf(item));

// With a word, so that nobody takes it for their own and the colour is not needed.
const forWhom = (one) => h('p', { key: 'for whom', class: 'shared-tag' }, sign(14), h('span', null, `For ${personOf(one.human)}, room ${one.room_name}`));
const decides = (one) => h('p', { key: 'decides', class: 'line shared-decides' }, sign(16), h('span', null, `${personOf(one.human)} decides`));

// Who wrote something, in the words of the guest.
function writerShared(one, item, message) {
  const author = writerAt(item, message);
  if (author) return author;
  if (typeof item.by_guest === 'string') return `${isMe(item.by_guest) ? 'You' : oneLine(item.by_guest, 64)}, for ${personOf(one.human)}`;
  return otherAuthor(item) || personOf(one.human);
}
const isMe = (name) => state.status.humans.some((human) => human.is_you && human.name === name);

function titleOfShared(kind, item, one) {
  if (kind === 'dialog') return `${nameIn(dialogFrom(item), one.key)} ${asksWhom(askOf(item), one)}`;
  if (kind === 'question') return `${nameIn(askerOf(item), one.key)} asks ${personOf(one.human)}`;
  return `Message to ${receiverIn(messageOf(item))}`;
}
// Claude asks the owner, and not the one who reads it here.
const asksWhom = ({ questions, permission }, one) => (permission ? dialogAsks({ permission })
  : `asks ${personOf(one.human)} ${questions.length === 1 ? 'a question' : `${questions.length} questions`}`);

const noteId = (item) => `shared-note ${idOf(item.id)}`;

function approvalShared(one, entry) {
  const { item, machine } = entry;
  const message = messageOf(item);
  const reason = itemBusy(one, item);
  return [
    cardTitle('ARROWS_LEFT_RIGHT', 'plain', titleOfShared('approval', item, one), `From ${writerShared(one, item, message)} · ${when(item.timestamp.millis)}`),
    messageSaid(idOf(item.id), message.text), filesShared(one, message),
    reasonLines(item),
    mayAnswer(one, receiverIn(message)) && h('div', { key: 'answer', class: 'line' },
      button('Allow', () => decideShared(one, entry, true), { icon: 'CHECK', look: 'primary', blocked: reason, 'data-answer': 'yes' }),
      button('Deny', () => decideShared(one, entry, false), { icon: 'X', look: 'danger', blocked: reason, 'data-answer': 'no' })),
    mayAnswer(one, receiverIn(message)) && note(`If you allow it, ${receiverIn(message)} gets it and works on it on ${machine}.`),
  ];
}

// They come through this computer, which fetches them from the owner's. They can only be
// read: there is no way for a guest to send one back.
function filesShared(one, message) {
  const files = message.attachments.map((file) => ({ ...file, room: one.room || undefined }));
  return files.length > 0 && h('div', { key: 'files', class: 'block shared-files' }, files.map((file, at) => latePart(chat, 'fileView', file, () => openFiles(files, at, { isFixed: true }))));
}

function questionShared(one, entry) {
  const { item } = entry;
  const { text, why, options } = item.event.question;
  const reason = itemBusy(one, item);
  const title = cardTitle('BELL_RINGING', 'warn', titleOfShared('question', item, one), when(item.timestamp.millis));
  if (!mayAnswer(one, askerOf(item))) {
    return [title, h('p', { key: 'text', class: 'text' }, text), reasonLine('Why', why),
      options.length > 0 && h('p', { key: 'options', class: 'small soft wrapped' }, `Answers to choose from: ${options.map((option) => oneLine(option, 200)).join(' · ')}`)];
  }
  const draft = draftKey(one, idOf(item.id));
  const written = draftAt(draft);
  const send = () => replyShared(one, entry, draftAt(draft), draft);
  return [title, h('p', { key: 'text', class: 'text' }, text), reasonLine('Why', why),
    options.length > 0 && h('div', { key: 'options', class: 'states' }, options.map((option, index) =>
      button(oneLine(option, 200), () => replyShared(one, entry, option), { key: `option ${index}`, blocked: reason, 'data-option': '' }))),
    h('div', { key: 'answer', class: 'line' },
      field(noteId(item), 'Write another answer', written, (value) => setDraft(draft, value, `Answer to ${nameIn(askerOf(item), one.key)}: ${oneLine(text, 120)}`), {
        onkeydown: (event) => {
          if (event.key !== 'Enter' || event.isComposing) return;
          event.preventDefault();
          send();
        },
      }),
      button('Answer', send, { look: 'primary', blocked: reason || (written.trim() ? null : 'Write an answer first') })),
  ];
}

// For a guest who can only read: what Claude asks, without anything to press.
function dialogRead(one, item) {
  const { questions, permission } = askOf(item);
  const title = titleOfShared('dialog', item, one);
  if (permission) {
    const shown = clean(permission.detail);
    return [cardTitle('SHIELD_CHECK', 'warn', title, when(item.timestamp.millis)),
      permission.is_cut && note('Only a part of it is shown.'),
      h('div', { key: 'detail', class: 'well command' }, h('pre', null, shown.trim() ? shown : '(nothing to show)'))];
  }
  return [cardTitle('ROBOT', 'agent', title, `stands still for ${span(item.timestamp.millis)}`),
    questions.map(({ text, options }, index) => h('div', { key: `question ${index}`, class: 'lines' }, h('p', { class: 'text medium' }, text),
      options.length > 0 && h('ul', { class: 'shared-options' }, options.map(({ label }) => h('li', null, label)))))];
}

// A card in the Inbox or on the page of the room. Its keys are its own, because the page
// looks for what it can answer only in rooms of the Human.
function sharedCard(one, entry) {
  const { kind, item } = entry;
  const id = idOf(item.id);
  const isDialog = kind === 'dialog';
  const mine = mayAnswer(one, agentOfItem(kind, item));
  return h('div', {
    key: `shared ${id}`, id: `card ${id}`, class: `waits shared-card ${isDialog && mine ? '' : 'plain-card'}`, role: 'group', tabindex: 0, 'data-item': '',
    'aria-label': `For ${personOf(one.human)}, room ${one.room_name}: ${titleOfShared(kind, item, one)}`, onkeydown: cardKey,
  }, forWhom(one),
  isDialog && mine ? dialogCard(item, one.key)
    : h('div', { key: 'about', class: 'block' }, isDialog ? dialogRead(one, item) : kind === 'question' ? questionShared(one, entry) : approvalShared(one, entry)),
  !mine && decides(one));
}

// A letter only goes to a button, and Enter then presses it. So no single key lets
// anything happen at somebody else's. Returns nothing: what it used goes no further.
function cardKey(event) {
  const card = event.currentTarget;
  const { target, key } = event;
  const isField = target.nodeName === 'TEXTAREA' || (target.nodeName === 'INPUT' && !/^(radio|checkbox)$/.test(target.type));
  if (event.isComposing || !isPlain(event)) return;
  let next = null;
  if (key === 'Escape') {
    if (target === card) return;
    next = card;
  } else if (isField) return;
  else if (key === 'Enter' && target === card) next = card.querySelector('.offer input, input, textarea, [data-answer="yes"]');
  else if (prefs.letters && /^[ad]$/.test(key)) next = card.querySelector(`[data-answer="${key === 'a' ? 'yes' : 'no'}"]`);
  else if (prefs.letters && /^[1-9]$/.test(key)) {
    const choice = card.querySelectorAll('.offer input')[key - 1];
    if (choice && isSteady()) choice.click();
    next = choice || card.querySelectorAll('[data-option]')[key - 1];
    if (!next) next = card;
  }
  if (!next) return;
  event.preventDefault();
  event.stopPropagation();
  next.focus({ focusVisible: true });
}

// What was written for something that is settled, or after the end. It is shown in full,
// until the Human has copied it or does not want it any more.
const keptTexts = (one) => lostTexts(one).map(({ key, text, label, drop }) => h('div', { key: `kept ${key}`, class: 'block shared-kept', role: 'group', 'aria-label': `Not sent: ${label}` },
  h('p', { class: 'line top' }, icon('WARNING', 16, 'warn'), h('span', { class: 'wrapped medium' }, 'This was not sent. Your text is kept here')),
  h('p', { class: 'small soft wrapped' }, label),
  h('p', { class: 'well said text' }, text),
  h('div', { class: 'line wraps' }, button('Copy the text', () => copyText(text, 'Copied your text'), { icon: 'COPY' }),
    button('Discard it', () => {
      drop();
      draw();
    }, { icon: 'TRASH', look: 'danger' }))));
