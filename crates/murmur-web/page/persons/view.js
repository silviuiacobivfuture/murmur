// Chats with people: their part of the list, and one of them. Each place says that this is
// a person, with a word, a sign and a colour, so that nobody takes it for an agent.

const PERSON_SIGN = 'USER';
const PERSON_LOOK = 'whose of-guest';
const signOfPerson = (pixels = 18) => icon(PERSON_SIGN, pixels, 'who-sign');

// How a person is: what the Human should know before they write.
function stateOfPerson(human) {
  const chat_ = chatOf(human);
  if (chat_.is_blocked) return { icon: 'PROHIBIT', word: 'Blocked by you', tone: 'warn', about: 'What they write waits. You see it if you take their messages again' };
  if (chat_.is_outdated) return { icon: 'WARNING', word: 'Needs an update', tone: 'warn', about: 'Their murmur is too old to show your message. They see it after they update murmur' };
  return isThere(human) ? { icon: 'CHECK_CIRCLE', word: 'Online', tone: 'good', about: 'One of their machines is connected' }
    : { icon: 'WIFI_SLASH', word: 'Not reachable', tone: 'plain', about: 'A message waits and arrives when one of their machines is back' };
}
const isThere = ({ machines: own }) => machines().some(({ name, online }) => online && own.includes(name));

// Drafts to somebody who left would be lost without a word.
const orphans = () => [...talk.drafts].filter(([to, draft]) => to.startsWith('@@') && !isEmptyDraft(draft) && !personNamed(to.slice(2)));

function personRows() {
  const wanted = talk.filter.trim();
  const all = people().filter((human) => !wanted || contains(talk.filter, called(human)));
  all.sort((a, b) => (chatOf(b).last_at || 0) - (chatOf(a).last_at || 0));
  const lost = orphans();
  if (!all.length && !lost.length) return null;
  return h('section', { key: 'people', class: 'person-rows', 'aria-label': 'People' }, h('h2', { class: 'talks-head small medium soft' }, 'People'),
    h('div', { class: 'block rows' }, all.map(personRow),
      lost.map(([to, draft]) => h('div', { key: to, class: 'line wraps' }, signOfPerson(), h('span', { class: 'lines grow' }, word(to.slice(2), 'medium'), faint(`Not in this room any more. Your text: ${oneLine(draft.text, 80) || plural(draft.files.length, 'file', 'files')}`)),
        draft.text.trim() && button('Copy', () => copyText(draft.text, 'Copied the text'), { small: true }), button('Discard', () => {
          draft.files.forEach(dropUpload);
          talk.drafts.delete(to);
          draw();
        }, { small: true })))));
}

function personRow(human) {
  const { name } = human;
  const chat_ = chatOf(human);
  const now_ = stateOfPerson(human);
  const draft = name && draftFor(draftOfPerson(name));
  const about = draft && !isEmptyDraft(draft) ? `Draft: ${oneLine(draft.text, 80) || plural(draft.files.length, 'file', 'files')}` : null;
  const news = chat_.unread || 0;
  const isShown = state.view === 'Person' && persons.open === name;
  // Without a name there is nothing to write to. Only an old room has such an owner.
  const open = () => (name ? openPerson(name) : addDone('This person has no name yet. Ask them to choose one'));
  return row({
    key: `person ${name}`, height: null, bleed: true, selected: isShown, paint: PERSON_LOOK, class: `row bleed person-row ${PERSON_LOOK}`,
    name: [`${called(human)}, a person`, now_.word, news > 0 && `${news} new`, about].filter(Boolean).join(', '),
  }, open, h('span', { class: 'glyph' }, signOfPerson()), h('span', { class: 'lines grow' },
    h('span', { class: 'line' }, h('span', { class: 'cut medium grow who-name' }, called(human)), chat_.last_at && h('span', { class: 'faint' }, when(chat_.last_at))),
    h('span', { class: 'line preview' }, h('span', { class: `small medium state ${now_.tone}`, 'data-tip': tipOf(now_) }, icon(now_.icon, 14, now_.tone), now_.word), about && faint(about),
      news > 0 && h('span', { class: 'count news', 'aria-label': `${news} new` }, news > 99 ? '99+' : news))));
}

// Beside the list where there is room, as the chats with agents.
function personView() {
  const name = persons.open;
  if (!isSplit()) return personTalk(name);
  return h('div', { key: 'split', class: 'split' }, h('div', { class: 'fills conversations' }, conversationList()), personTalk(name));
}

function personTalk(name) {
  const human = name && personNamed(name);
  if (!human) return h('div', { key: 'gone', class: 'fills' }, empty(PERSON_SIGN, name ? `${name} is not in this room any more` : 'Choose a person', 'They left the room or have another name now. Chats shows who is there.', line(button('Chats', () => openView('Messages'), { look: 'primary' }))));
  // It draws files and text.
  if (!chat.made) return h('div', { key: 'coming', class: 'fills' }, lateView(chat, 'goneBlock', name));
  loadTalk(name);
  setTimeout(() => seePerson(human));
  const now_ = stateOfPerson(human);
  const { is_blocked: isBlocked } = chatOf(human);
  return h('div', { key: `person ${name}`, class: `fills person-talk ${PERSON_LOOK}` },
    h('header', { class: 'line head' }, iconButton('ARROW_LEFT', 'Back', goBack),
      h('div', { class: 'lines grow' }, h('h1', { class: 'line title' }, signOfPerson(20), h('span', { class: 'cut who-name' }, name)),
        h('p', { class: 'line small soft' }, icon(now_.icon, 14, now_.tone), h('span', { class: 'cut', 'data-tip': tipOf(now_) }, `${now_.word} · ${human.machines.join(', ')}`))),
      actionMenu('person-menu', `More for ${name}`, personActs(human))),
    h('p', { key: 'sign', class: 'person-line', role: 'note' }, signOfPerson(16), h('span', null, `${name} is a person. Only you two see this chat. No agent gets it.`)),
    personMessages(human),
    isBlocked ? h('div', { key: 'foot', class: 'well line wraps person-foot' }, grow(word(`You blocked ${name}. You get nothing from them, and they are not told.`, 'small wrapped')),
      button('Take messages again', () => act(blockPerson(name, false)), { look: 'primary', blocked: blocked() }))
      : personComposer(human));
}

const personActs = ({ name, chat: chat_ }) => [
  { name: 'Ask for an agent', about: 'You say what it is for, and they decide.', icon: 'ROBOT', blocked: blocked() || (chat_ && chat_.is_blocked ? `You blocked ${name}` : null), run: () => withScript(shareScript, ({ askForAgent }) => askForAgent(name)) },
  chat_ && chat_.is_blocked
    ? { name: 'Take messages again', about: 'What they wrote in between arrives now.', icon: 'CHECK', blocked: blocked(), run: () => act(blockPerson(name, false)) }
    : { name: 'Block', about: 'You get nothing from them any more.', icon: 'PROHIBIT', blocked: blocked(), run: () => openOverlay(askFirst(`Block ${name}?`, `You get no message from ${name} any more, and they are not told. They stay in the room. You can change this at any time.`, 'Block', blockPerson(name, true))) },
];

const PERSON_MARKS = {
  waits: ['HOURGLASS', 'Not there yet', 'None of their machines has it yet. It arrives by itself'],
  arrived: ['CHECK', 'Delivered', 'It is on a machine of theirs'],
  read: ['CHECK_CIRCLE', 'Read', 'They looked at it'],
};

function personMessages(human) {
  const { name } = human;
  const talked = talkWith(name);
  const rows = [];
  let day = null;
  for (const line_ of [...talked.lines].reverse()) {
    const { millis } = line_.at;
    if (dayOf_(millis) !== day) rows.push(h('p', { key: `day ${dayOf_(millis)}`, class: 'faint day' }, dayOf_(millis)));
    day = dayOf_(millis);
    if (talked.fresh && talked.fresh.first === idOf(line_.id)) rows.push(h('p', { key: 'new', id: 'first-new', class: 'first-new', role: 'separator' }, `${talked.fresh.count} new`));
    rows.push(personMessage(human, line_, talked.lines));
  }
  return h('div', {
    key: `messages ${name}`, id: 'messages', class: 'scroll edge messages', 'data-with': draftOfPerson(name), 'data-shared': '', tabindex: 0, 'aria-label': `Messages with ${name}, a person`,
    onscroll: ({ target }) => {
      noteRest(target);
      seePerson(human);
    },
  },
  talked.failure && h('p', { key: 'failed', class: 'line wraps small bad', role: 'alert' }, `The newest messages did not load: ${clean(talked.failure.message)}`, button('Try again', () => {
    talked.status = null;
    draw();
  }, { small: true })),
  talked.more && h('p', { key: 'more', class: 'earlier' }, button('Load earlier messages', () => olderOfPerson(name), { small: true, blocked: talked.isLoading ? 'Loading them' : blocked() })),
  rows.length ? rows : talked.isLoaded ? empty('CHAT_TEXT', `No messages with ${name} yet`, `Write below. ${name} gets it on all their machines.`) : !talked.failure && waitFor('Loading messages'));
}

const dayOf_ = (millis) => new Date(millis).toLocaleDateString(undefined, { weekday: 'long', day: 'numeric', month: 'long' });
const clock_ = (millis) => new Date(millis).toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' });

function personMessage({ name }, line_, all) {
  const key = idOf(line_.id);
  const { is_yours: isMine, attachments: files = [] } = line_;
  const answered = line_.reply_to && all.find((other) => idOf(other.id) === idOf(line_.reply_to));
  const mark = PERSON_MARKS[line_.state];
  return h('article', { key, class: `spoken whose ${isMine ? 'of-me mine' : 'of-guest'}`, 'data-message': '', 'data-item': key, tabindex: -1, 'aria-label': `${isMine ? 'You' : name}, ${exact(line_.at.millis)}` },
    !isMine && h('div', { class: 'line message-title' }, signOfPerson(16), h('h2', { class: 'cut medium small who-name' }, name), faint(`on ${line_.machine}`)),
    h('div', { class: 'bubble who-said' },
      line_.reply_to && h('p', { class: 'line quote' }, icon('ARROW_BEND_UP_LEFT', 14), faint(answered ? oneLine(answered.text, 120) || plural((answered.attachments || []).length, 'file', 'files') : 'An earlier message')),
      line_.text.trim() && h('div', { key: 'text', class: 'said-text' }, chat.made.paintText(line_.text)),
      files.map((file, at) => chat.made.fileView(file, () => openFiles(files, at, { isFixed: true })))),
    h('div', { key: 'foot', class: 'states foot' }, h('time', { class: 'faint', 'data-tip': exact(line_.at.millis) }, clock_(line_.at.millis)),
      isMine && mark && badge(mark[0], mark[1], 'plain', mark[2]),
      iconButton('ARROW_BEND_UP_LEFT', 'Reply', () => {
        const to = draftOfPerson(name);
        talk.drafts.set(to, Object.assign(draftFor(to), { reply: { id: line_.id, start: oneLine(line_.text, 80) || plural(files.length, 'file', 'files') } }));
        wantFocus('composer');
        draw();
      }, { small: true }),
      line_.text.trim() && iconButton('COPY', 'Copy the text', () => copyText(line_.text, 'Copied the message'), { small: true })));
}

function personComposer({ name }) {
  const to = draftOfPerson(name);
  const draft = draftFor(to);
  const change = () => {
    if (isEmptyDraft(draft) && !draft.reply && !draft.note) talk.drafts.delete(to);
    else talk.drafts.set(to, draft);
    draw();
  };
  const { reply, sending } = draft;
  const hint = `Write to ${name}, a person`;
  const now_ = stateOfPerson(personNamed(name));
  return h('div', { key: 'composer', class: `well composer who-edge ${PERSON_LOOK} ${isResting(draft) ? 'resting' : ''}` },
    reply && h('div', { key: 'reply', class: 'line' }, icon('ARROW_BEND_UP_LEFT', 14), grow(faint('Reply to'), faint(reply.start)),
      iconButton('X', 'Do not reply to this message', () => {
        draft.reply = null;
        change();
      })),
    h('div', { key: 'text', class: 'writes' }, h('span', { class: 'who-to' }, signOfPerson()), h('textarea', {
      id: 'composer', rows: isPhone() ? 1 : 2, placeholder: hint, 'aria-label': hint, value: draft.text, readonly: sending,
      onfocus: () => {
        if (isWriting) return;
        isWriting = true;
        draw();
      },
      onblur: stopWriting,
      oninput: (event) => {
        draft.text = event.target.value;
        draft.note = null;
        change();
      },
      onpaste: (event) => chat.made.pasteInto(event, draft, change),
      onkeydown: (event) => {
        if (!isSendKey(event)) return;
        event.preventDefault();
        sendToPerson(name);
      },
    })),
    draftFiles(draft, sending, change),
    h('div', { key: 'actions', class: 'line actions' },
      button('Attach files', () => pickFiles((files) => {
        addFiles(draft, files);
        change();
      }), { icon: 'PAPERCLIP', look: 'bare', bareIcon: true, small: true, blocked: sending && 'It is being sent' }),
      h('span', { class: 'line grow noted' }, word(now_.icon === 'CHECK_CIRCLE' ? `Only ${name} gets it` : now_.about, 'small soft wrapped')),
      button(sending ? 'Sending' : 'Send', () => sendToPerson(name), { icon: 'PAPER_PLANE_RIGHT', look: 'primary', small: true, blocked: whyNotPerson(name, draft) })));
}
