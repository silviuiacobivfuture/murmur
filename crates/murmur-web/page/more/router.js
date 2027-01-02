// The chat with the router, the one agent that is in no room: what the Human wrote, what
// it answered, and where each message went, with a way to send it somewhere else.

const ROUTER_CHAT = 100;
const routerTalk = { items: null, failure: null, isLoading: false, again: false, draft: null };

// Such an entry holds its content as a text, so that later versions can add to it.
function readStep(item) {
  const { routed } = item.event;
  return typeof routed === 'string' ? { ...item, event: { routed: JSON.parse(routed) } } : item;
}

async function loadRouterTalk() {
  if (isLocked()) return;
  // What changed while it was read is read once more.
  if (routerTalk.isLoading) {
    routerTalk.again = true;
    return;
  }
  routerTalk.isLoading = true;
  try {
    routerTalk.items = (await call('asks/route', { ask: 'chat', limit: ROUTER_CHAT })).map(readStep).reverse();
    routerTalk.failure = null;
  } catch (failure) {
    if (!isPinMissing(failure)) routerTalk.failure = failure;
  }
  routerTalk.isLoading = false;
  draw();
  if (routerTalk.again) {
    routerTalk.again = false;
    loadRouterTalk();
  }
}

// Whether the Human wants to see the address before every message.
async function asksFirst() {
  await loadRouting();
  return Boolean(routing.always);
}

// Gives the words to the router. Its chat then shows what became of them.
function sayToRouter(edit, draft) {
  draft.sending = true;
  act({
    kind: 'say', path: 'say', patience: draft.files.length ? 300000 : 25000,
    body: { text: draft.text.trimEnd(), files: draft.files.map(({ id }) => id) },
    after: () => {
      if (unaddressed.draft === draft) unaddressed.draft = null;
      if (routerTalk.draft === draft) routerTalk.draft = null;
      if (edit && state.overlay === edit) state.overlay = null;
      if (state.view === 'Router') loadRouterTalk();
      else openView('Router');
    },
    refuse: (failure) => {
      draft.sending = false;
      if (failure.code === 'web.unknown_upload') uploadAgain(draft.files);
      // It went away meanwhile, so the quick way does it.
      if (failure.code === 'route.away' && edit && state.overlay === edit) {
        edit.isQuick = true;
        findPlace(edit);
      } else if (edit && state.overlay === edit) Object.assign(edit, { failure });
      else addProblem('The router did not get your message. Your text is kept', failure);
    },
  });
}

function routerView() {
  const now = routerNow();
  const { items, failure } = routerTalk;
  const [glyph, tone, name] = now.state === 'off' ? ['PROHIBIT', 'plain', 'Off'] : now.is_busy ? ['LIGHTNING', 'good', 'Working'] : ROUTER_STATES[now.state];
  return h('div', { key: 'router-talk', class: 'fills' },
    h('header', { key: 'head', class: 'line head' }, iconButton('ARROW_LEFT', 'Back', goBack, { tip: 'Back (Esc)' }),
      h('span', { class: 'line grow' }, h('h1', { class: 'line title' }, icon('TREE_STRUCTURE', 20, 'accent'), 'Router')),
      badge(glyph, name, tone, now.words || ROUTER_ABOUT), now.state === 'away' && button('Start it again', () => turnRouter(true), { blocked: blocked() }),
      button('Settings', () => openView('Settings'), { icon: 'GEAR', bareIcon: isPhone(), tip: 'Turn it on or off' })),
    h('p', { key: 'about', class: 'faint about', role: 'status' }, now.words || ROUTER_ABOUT),
    isLocked() ? lockedPart()
      : failure && !items ? h('div', { key: 'failure', class: 'notice bad', role: 'alert' }, failureLines(failure), line(button('Try again', loadRouterTalk)))
        : !items ? routerWaits() : routerMessages(items),
    !isLocked() && routerField(now));
}

// After unlocking nobody has asked for it yet.
function routerWaits() {
  if (!routerTalk.isLoading) setTimeout(loadRouterTalk);
  return waitFor('Loading messages');
}

function routerMessages(items) {
  if (!items.length) return empty('TREE_STRUCTURE', 'Nobody wrote to the router yet', 'Write below what should be done. You need not know which agent does it.');
  const sent = new Map();
  for (const { event } of items) if (event.routed && event.routed.handed) sent.set(idOf(event.routed.handed.message), event.routed.handed);
  noteRouterRead(items);
  return h('div', { key: 'messages router', id: 'messages', class: 'scroll edge messages', 'data-with': 'router', tabindex: 0, 'aria-label': 'Messages with the router' },
    items.map((item) => routerLine(item, sent)));
}

// An answer is read once it is on screen here. Until then it is in the Inbox.
function noteRouterRead(items) {
  if (document.hidden || !isOnline()) return;
  const shown = new Set(items.map(({ id }) => idOf(id)));
  const seen = newAnswers().filter((entry) => !entry.room && shown.has(keyOf(entry)) && !inbox.tried.has(keyOf(entry)));
  // Not while the page is drawn.
  if (seen.length) setTimeout(() => markRead(seen.filter((entry) => !inbox.tried.has(keyOf(entry))), false));
}

// What took the quick way. Its room has it, so it cannot go elsewhere from here.
const quickLine = (key, time, one) => h('article', { key, class: 'spoken whose of-me mine', tabindex: -1, 'aria-label': 'You' },
  h('div', { class: 'bubble who-said' }, h('div', { class: 'said-text' }, chat.made ? chat.made.paintText(one.text) : one.text),
    one.files > 0 && faint(plural(one.files, 'file', 'files'))),
  h('div', { class: 'line', role: 'note' }, icon('ARROWS_LEFT_RIGHT', 16, 'accent'), h('span', { class: 'small medium grow' }, `Sent to ${at(one.to)} in ${one.room_name} without the router`),
    button('Open', () => openHanded(one), { small: true, 'aria-label': `Open the chat with ${at(one.to)}` })),
  h('div', { class: 'states foot' }, time));

function routerLine(item, sent) {
  const { event } = item;
  const key = idOf(item.id);
  const time = h('time', { class: 'faint', 'data-tip': exact(item.timestamp.millis) }, when(item.timestamp.millis));
  if (event.routed && event.routed.quick) return quickLine(key, time, event.routed.quick);
  if (event.routed) {
    const one = event.routed.handed;
    // A later one counts.
    if (!one || sent.get(idOf(one.message)) !== one) return null;
    return h('div', { key, class: 'line', role: 'note' }, icon('ARROWS_LEFT_RIGHT', 16, 'accent'),
      h('span', { class: 'lines grow' }, h('span', { class: 'small medium' }, `${one.by_human ? 'You sent it' : 'Sent'} to ${at(one.to)} in ${one.room_name}`), one.note && faint(oneLine(one.note, 300))),
      button('Open', () => openHanded(one), { small: true, 'aria-label': `Open the chat with ${at(one.to)}` }),
      button('Send elsewhere', () => openElsewhere(one.message), { small: true, icon: 'ARROWS_LEFT_RIGHT', blocked: blocked() }));
  }
  const message = event.message || event.answer;
  if (!message) return null;
  const isMine = Boolean(event.message);
  const files = message.attachments || [];
  return h('article', { key, class: `spoken whose of-${isMine ? 'me' : 'mine'} ${isMine ? 'mine' : ''}`, tabindex: -1, 'aria-label': `${isMine ? 'You' : 'Router'}, ${exact(item.timestamp.millis)}` },
    h('div', { class: 'bubble who-said' }, h('div', { class: 'said-text' }, chat.made ? chat.made.paintText(message.text) : message.text),
      files.map((file) => faint(`${oneLine(file.name, 80)}, ${size(file.size)}`))),
    h('div', { class: 'states foot' }, time, isMine && !sent.has(key) && button('Send it myself', () => openElsewhere(item.id), { small: true, look: 'bare', blocked: blocked() })));
}

function openHanded({ room, to }) {
  const known = rooms().find(({ id }) => id === room);
  if (!known) {
    addNo(`${thisMachine()} is not in that room, so its chats are not here`);
    draw();
    return;
  }
  if (room !== here.id) {
    if (whyNotGo(room)) {
      addNo(whyNotGo(room));
      draw();
      return;
    }
    switchRoom(room);
  }
  openConversation(at(to));
}

function routerField(now) {
  if (now.state === 'off') return line(button('Turn on the router', () => turnRouter(true), { look: 'primary', blocked: blocked() }));
  if (!chat.made) withScript(chat, draw);
  routerTalk.draft ||= newDraft();
  const { draft } = routerTalk;
  const isHere = now.state === 'here';
  // None runs: the quick way takes the same draft, and one starts for the next message.
  const send = () => {
    if (whyNotReady(draft)) return;
    if (isHere) sayToRouter(null, draft);
    else {
      openOverlay(routeEdit());
      unaddressed.draft = draft;
      routerTalk.draft = null;
      findPlace(state.overlay);
    }
  };
  const hint = isHere ? 'Write to the router' : 'What should be done?';
  return h('div', { key: 'composer', class: 'well composer' },
    h('div', { key: 'text', class: 'writes' }, h('textarea', {
      id: 'composer', rows: 2, placeholder: hint, 'aria-label': hint, value: draft.text, readonly: draft.sending,
      oninput: (event) => {
        draft.text = event.target.value;
        draft.note = null;
        draw();
      },
      onpaste: (event) => chat.made && chat.made.pasteInto(event, draft, draw),
      onkeydown: (event) => {
        if (!isSendKey(event)) return;
        event.preventDefault();
        send();
      },
    })),
    draftFiles(draft, draft.sending),
    h('div', { key: 'actions', class: 'line actions' },
      button('Attach files', () => pickFiles((files) => {
        addFiles(draft, files);
        draw();
      }), { icon: 'PAPERCLIP', look: 'bare', bareIcon: true, small: true, blocked: draft.sending && 'It is being sent' }),
      h('span', { class: 'line grow noted' }, word(isHere ? 'It hands your words on as they are' : 'No router runs yet, so murmur finds the agent', 'small soft')),
      button(draft.sending ? 'Sending' : 'Send', send, { icon: 'PAPER_PLANE_RIGHT', look: 'primary', small: true, blocked: whyNotReady(draft) })));
}

// Another agent for a message that the router had.
function openElsewhere(message) {
  const edit = { kind: 'elsewhere', message, targets: null, failure: null, query: '', isBusy: false, view: elsewhereView };
  openOverlay(edit);
  call('asks/route', { ask: 'places' }, 75000).then(({ targets }) => { edit.targets = targets; }, (failure) => { edit.failure = failure; }).finally(draw);
}
OVERLAY_FOCUS.elsewhere = () => 'elsewhere';

function elsewhereView(edit) {
  const { targets, failure, query } = edit;
  const found = (targets || []).filter((one) => contains(query, at(one.to), one.room_name, one.project || '', one.title || ''));
  return [
    overlayTitle('Who gets it instead?'),
    note('The agent that has it now loses it, if it did not read it yet.'),
    failure && h('div', { key: 'failure', role: 'alert' }, failureLines(failure)),
    field('elsewhere', 'Agent, room or project', query, (value) => { edit.query = value; }, { icon: 'MAGNIFYING_GLASS' }),
    !targets && !failure && waitFor('Looking at all your rooms'),
    targets && !found.length && note(targets.length ? 'No agent has this name' : 'No agent of yours can get a message now'),
    h('div', { key: 'targets', class: 'lines rows scroll' }, found.map((one) => targetRow(edit, one))),
  ];
}

function targetRow(edit, one) {
  const about = [one.room_name, one.project, one.leads && 'lead', !one.is_open && 'closed', one.title].filter(Boolean).map((text) => oneLine(text, 80)).join(' · ');
  return row({ key: `${one.room} ${at(one.to)}`, name: `Send to ${at(one.to)}, ${about}`, 'aria-disabled': edit.isBusy ? 'true' : null }, () => sendElsewhere(edit, one),
    icon(one.leads ? 'CROWN' : 'ROBOT', 18, one.leads ? 'lead' : 'agent'), h('span', { class: 'lines grow' }, word(at(one.to), 'medium'), faint(about)));
}

function sendElsewhere(edit, { room, to }) {
  if (edit.isBusy || blocked()) return;
  Object.assign(edit, { isBusy: true, failure: null });
  act({
    kind: 'elsewhere', to, path: 'asks/route', patience: 75000, body: { ask: 'elsewhere', message: edit.message, room, to },
    after: () => {
      if (state.overlay === edit) state.overlay = null;
      loadRouterTalk();
    },
    refuse: (failure) => {
      edit.isBusy = false;
      if (state.overlay === edit) Object.assign(edit, { failure });
      else addProblem(`${at(to)} did not get the message`, failure);
    },
  });
}

Object.assign(CARD_TEXTS, {
  say: [() => 'The router did not get your message. Your text is kept', () => 'The router has your message'],
  elsewhere: [({ to }) => `${at(to)} did not get the message`, ({ to }, reply) => `${at(to)} has the message now${reply && reply.kept_by ? `. ${at(reply.kept_by)} keeps it too` : ''}`],
});
