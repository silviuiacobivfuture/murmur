// Writes a message to an agent or group, always as the Human.

const TALLEST = 180;

const newDraft = () => ({ text: '', files: [], reply: null, sending: false, askEach: false, edit: null });
const draftFor = (to) => talk.drafts.get(to) || newDraft();
// A message for which murmur looks for the agent. It belongs to no room.
const unaddressed = { draft: null };
const isEmptyDraft = (draft) => !draft.text.trim() && !draft.files.length;
// In any room. With `lost` only those that this browser does not keep.
const unsentDrafts = (lost = false) => [talk, ...here.elsewhere.values(), { drafts: new Map(unaddressed.draft ? [['', unaddressed.draft]] : []), picks: new Map() }]
  .flatMap(({ drafts, picks }) => [...[...drafts].filter(([to, draft]) => !isEmptyDraft(draft) && (!lost || !to || draft.edit || draft.files.length)), ...[...picks.values()].filter(isTouched)]).length;

function markSending(to, sending) {
  const draft = talk.drafts.get(to);
  if (draft) draft.sending = sending;
}

// A browser does not say where a file is, but when it was changed.
const isSameFile = (one, other) => one.name === other.name && one.size === other.size && one.file.lastModified === other.file.lastModified;

function addFiles(draft, files) {
  const added = [];
  let again = 0;
  for (const file of files) {
    if ([...draft.files, ...added].some((other) => isSameFile(file, other))) again += 1;
    else added.push(file);
  }
  const left = added.splice(Math.max(MAX_ATTACHED - draft.files.length, 0)).length;
  const isMore = left > 0 && `A message can have ${MAX_ATTACHED} files. ${left === 1 ? '1 was' : `${left} were`} left out`;
  const text = isMore || (again > 0 && (again === 1 ? 'This file is already attached' : `${again} files were already attached`));
  draft.note = text ? { text } : null;
  draft.files.push(...added);
  startUploads(added);
}

// Says why nothing can be written there, if that is so.
function cannotWrite(to) {
  const isSo = Boolean(to) && isGone(to);
  if (isSo) {
    addDone(whyNobody(to));
    notices.done.isNo = true;
    draw();
  }
  return isSo;
}

function attach(to, files) {
  if (cannotWrite(to)) return;
  const draft = draftFor(to);
  addFiles(draft, files);
  talk.drafts.set(to, draft);
  // Where one can already write to it, the view stays.
  if (isInLayout(to) || (state.view === 'Work' && workedBy() === to)) draw();
  else openConversation(to);
}

const attachTo = (to) => cannotWrite(to) || pickFiles((files) => attach(to, files));

// Whether the Human is writing. Leaving the field for a button beside it does
// not end that, since the button would move away under the finger.
let isWriting = false;
function stopWriting() {
  setTimeout(() => {
    const { activeElement: element } = document;
    if (!isWriting || (element && element.matches('.composer textarea'))) return;
    if (element && element.closest('.composer')) {
      stopWriting();
      return;
    }
    isWriting = false;
    draw();
  }, 250);
}

// On small screens an empty field nobody writes in is one line.
const isResting = (draft) => isNarrow() && !isWriting && isEmptyDraft(draft) && !draft.reply && !draft.edit;

// On a touch keyboard Enter is the only way to a new line.
const isSendKey = (event) => event.key === 'Enter' && isPlain(event) && !event.shiftKey && !event.isComposing && !isTouch.matches;

// Drawn by the script of a conversation, which a sheet may have to load first.
function draftFiles(draft, isBusy, change = draw) {
  if (chat.made) return chat.made.givenView(draft, isBusy, change);
  if (draft.files.length && !chat.loading && !chat.failure) withScript(chat, draw);
  return draft.files.length > 0 && faint(plural(draft.files.length, 'file', 'files'));
}

// Several can be on the page of the layout herdr, each with its own `id`.
function composer(to, id = 'composer') {
  if (isGone(to)) return latePart(chat, 'goneBlock', to);
  const draft = draftFor(to);
  const resting = isResting(draft);
  const change = () => {
    if (isEmptyDraft(draft) && !draft.reply && !draft.askEach && !draft.edit && !draft.note) talk.drafts.delete(to);
    else talk.drafts.set(to, draft);
    draw();
  };
  const { reply, sending, edit } = draft;
  const look = lookOf(to);
  const more = chat.made;
  const write = (text) => {
    draft.text = text;
    draft.note = null;
    change();
  };
  const seat = seatHere(to, draft);
  // Where there is room it is on the line of the buttons.
  const isApart = isPhone() || layout.isOpen;
  // A phone shows less than the whole line, and the machine is at its end.
  const hint = `Write to ${isGroup(to) ? plural(inGroup(to).length, 'agent', 'agents') : nameIn(to, here.id, isPhone() || layout.isOpen ? 12 : 24)}`;
  return h('div', { key: 'composer', class: `well composer who-edge ${look.paint} ${resting ? 'resting' : ''}` },
    reply && h('div', { key: 'reply', class: 'line' }, icon('ARROW_BEND_UP_LEFT', 14),
      grow(faint('Reply to'), reply.whose && h('span', { class: `who-mark ${reply.whose.paint}` }, whoIcon(reply.whose, 14), h('span', { class: 'cut who-name' }, reply.name)), faint(reply.start)),
      iconButton('X', 'Do not reply to this message', () => {
        draft.reply = null;
        change();
      })),
    edit && h('div', { key: 'edit', class: 'line' }, icon('PENCIL_SIMPLE', 16, 'accent'),
      grow(faint(edit.files ? `Change your message. Its ${edit.files === 1 ? 'file stays' : 'files stay'}` : 'Change your message')),
      iconButton('X', 'Leave the message as it is', () => stopEdit(to))),
    more && more.namesOffered(to, id, write),
    seat && driveScript.made.commandMenu(seat, draft.text, write),
    h('div', { key: 'text', class: 'writes' }, h('span', { class: 'who-to' }, whoIcon(look, 18)), h('textarea', {
      id, rows: resting || isPhone() ? 1 : 2, placeholder: isPhone() && !layout.isOpen ? 'Message' : hint, 'aria-label': hint, value: draft.text, readonly: sending,
      onfocus: () => {
        if (isWriting) return;
        isWriting = true;
        draw();
      },
      onblur: stopWriting,
      oninput: (event) => {
        if (more) more.offerNames(to, event.target);
        write(event.target.value);
      },
      onpaste: (event) => {
        if (more) more.pasteInto(event, draft, change);
      },
      onkeydown: (event) => {
        if (more && more.nameKey(event, write)) return;
        if (seat && driveScript.made.commandKey(event, seat, draft.text, write)) return;
        if (event.key === 'Escape' && draft.edit) {
          event.preventDefault();
          event.stopPropagation();
          stopEdit(to);
        }
        if (!isSendKey(event)) return;
        event.preventDefault();
        sendDraft(to);
      },
    })),
    draftFiles(draft, sending, change),
    isApart && !edit && permission(draft, change),
    h('div', { key: 'actions', class: 'line actions' },
      button('Attach files', () => attachTo(to), { icon: 'PAPERCLIP', look: 'bare', bareIcon: true, small: true, tip: `Attach files (Alt+O)`, blocked: edit ? 'Its files stay as they are' : sending && 'It is being sent' }),
      !isApart && !edit && permission(draft, change),
      h('span', { class: 'line grow noted' }, composerNote(to)),
      button(sending ? 'Sending' : 'Send', () => sendDraft(to), {
        icon: 'PAPER_PLANE_RIGHT', look: 'primary', small: true, tip: isTouch.matches ? null : 'Enter', blocked: whyNotSend(to, draft),
      })));
}

// Whether agents may write to each other about this message without asking.
const permission = (draft, change) => h('label', {
  key: 'permission', class: 'line permission',
  'data-tip': 'On: agents may message each other about this task at once. It ends with your next message, and policies such as Block still apply.\nOff: you allow each of those messages, as the receiving agent\'s policy says.',
}, h('input', {
  type: 'checkbox', checked: !draft.askEach, disabled: draft.sending,
  onchange: (event) => {
    draft.askEach = !event.target.checked;
    change();
  },
}), h('span', { class: 'small' }, 'Let agents work together on this without asking me'));

// Back to what was in the field before.
function stopEdit(to) {
  const { before } = draftFor(to).edit;
  if (before.trim()) talk.drafts.set(to, { ...newDraft(), text: before });
  else talk.drafts.delete(to);
  wantFocus('composer');
}

// What begins with a slash can be a command of this agent, see `drive/commands.js`.
const seatHere = (to, { text, edit }) => (edit || !text.startsWith('/') ? null : latePart(driveScript, 'seatOf', to));
const isCommand = (text) => /^\/[\p{L}\p{N}][\p{L}\p{N}_:.-]*(\s|$)/u.test(text);
const isOwnCommand = (to, { text }) => isCommand(text) && !isGroup(to) && agentAt(to)?.machine.is_foreign === false;

// Why a message would reach nobody.
function whyNobody(to) {
  if (isGone(to)) return `${titleOf(to)} was removed from this room. You can read the chat, but you cannot write to it.`;
  if (!isGroup(to)) return null;
  return !state.status || inGroup(to).length ? null : 'No agent is in this group now';
}

const whyNotSend = (to, draft) => (!draft.sending && whyNobody(to)) || whyNotReady(draft);

function whyNotReady(draft) {
  if (draft.sending) return 'It is being sent';
  if (draft.edit && !draft.text.trim() && !draft.edit.files) return 'Write something first';
  if (!draft.edit && isEmptyDraft(draft)) return 'Write something or attach a file first';
  if (draft.files.some((file) => file.failure)) return 'A file cannot be sent. Remove it first';
  if (draft.files.some(isUploading)) return 'The files are still being uploaded';
  return blocked();
}

function sendDraft(to) {
  const draft = draftFor(to);
  if (whyNotSend(to, draft)) return;
  talk.names = null;
  if (!draft.edit && isOwnCommand(to, draft)) {
    withScript(driveScript, ({ runDraft }) => runDraft(to, draft));
    return;
  }
  draft.sending = true;
  if (draft.edit) {
    act({
      kind: 'again', to, path: 'again', body: { messages: draft.edit.messages, text: draft.text.trimEnd() },
      after: () => stopEdit(to),
      refuse: (failure) => {
        markSending(to, false);
        // It arrived meanwhile, so this can only be a new message.
        if (failure.code === 'message.arrived') draft.edit = null;
        addProblem(failure.code === 'message.arrived' ? 'The agent already has your message. Your new text is still here. Send it as a new message' : 'Your message was not changed. Your text is kept', failure);
      },
    });
    return;
  }
  act({
    kind: 'send', to, path: 'send', patience: draft.files.length ? 300000 : 25000,
    body: {
      to, text: draft.text.trimEnd(), reply_to: draft.reply && draft.reply.id, files: draft.files.map((file) => file.id),
      together: !draft.askEach,
    },
  });
  if (mayFocus()) wantFocus('composer');
}

// What will happen to the message, before it is sent.
function composerNote(to) {
  if (whyNobody(to)) return h('span', { class: 'small warn' }, whyNobody(to));
  if (isGroup(to)) return word(`Sent as you to ${aboutGroup(to).replace(/^[EA]/, (letter) => letter.toLowerCase())}`, 'small soft');
  const found = agentAt(to);
  if (isOwnCommand(to, draftFor(to))) return word('Runs in the agent, as you', 'small soft');
  const policy = found && found.agent.policy.policy;
  if (policy === 'block') return word('This agent blocks messages, so it will be rejected', 'small warn');
  if (found && !found.machine.online) return word(`${found.machine.name} is offline, so it will wait`, 'small warn');
  if (policy === 'inbox') return word('Sent as you. The agent reads it on its next turn', 'small soft');
  return word(isTouch.matches ? 'Sent as you' : 'Sent as you. Shift+Enter for a new line', 'small soft');
}

// Grows with the text, up to a limit.
function fitComposer() {
  const text = document.getElementById('composer');
  if (!text) return;
  // Measuring takes long beside many messages, so only if something changed.
  const sign = `${text.value} ${text.clientWidth} ${text.rows}`;
  if (text.fitted === sign) return;
  text.fitted = sign;
  text.style.height = 'auto';
  text.style.height = `${Math.min(text.scrollHeight, TALLEST)}px`;
}
