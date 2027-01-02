// Writes a message without an address: murmur chooses who gets it, in any room, and
// asks if it is not sure.
//
// What is written is in `unaddressed.draft` until it was sent, whatever is closed.

// As long as the computer may need to find somebody.
const ROUTE_PATIENCE = 60000;

const routeEdit = () => {
  unaddressed.draft ||= newDraft();
  // It takes what is pasted.
  if (!chat.made) withScript(chat, draw);
  return { kind: 'route', failure: null, isLooking: false, places: null, why: null, view: routeView };
};
OVERLAY_FOCUS.route = () => 'route-text';

const inRoom = ({ to, room_name: name }) => `${at(to)} in ${name}`;

function whyNotRoute(edit, draft) {
  if (edit.isLooking) return 'murmur is looking for who gets it';
  return whyNotReady(draft);
}

async function findPlace(edit) {
  const { draft } = unaddressed;
  if (whyNotRoute(edit, draft)) return;
  // Whoever wants to see the address first, or to allow each message, gets the quick way.
  if (!edit.isQuick && !draft.askEach && routerNow().state === 'here' && !(await asksFirst())) {
    if (state.overlay === edit && !whyNotRoute(edit, draft)) sayToRouter(edit, draft);
    return;
  }
  Object.assign(edit, { failure: null, isLooking: true });
  draw();
  let found = null;
  let failure = null;
  try {
    found = await call('asks/route', { ask: 'find', text: draft.text, files: draft.files.map(({ name }) => name) }, ROUTE_PATIENCE, '');
  } catch (error) {
    failure = error;
  }
  edit.isLooking = false;
  // Whoever closed it meanwhile did not want it to be sent.
  if (state.overlay !== edit) return;
  if (failure) Object.assign(edit, { failure });
  else if (found.sure) {
    sendTo(edit, found.places[0]);
    return;
  } else {
    Object.assign(edit, { places: found.places, chosen: 0, why: found.failure || null });
    wantFocus('place-0');
  }
  draw();
}

// Sends it in the room of the place, which can be one that is not shown. If that asks
// for its PIN, it goes on after that.
function sendTo(edit, place) {
  const { draft } = unaddressed;
  if (whyNotRoute(edit, draft)) return;
  draft.sending = true;
  act({
    kind: 'routed', place, path: 'send', room: place.room, patience: draft.files.length ? 300000 : 25000,
    body: { to: at(place.to), text: draft.text.trimEnd(), reply_to: null, files: draft.files.map(({ id }) => id), together: !draft.askEach },
    open: { room: place.room, view: 'Messages', who: at(place.to) },
    after: () => {
      unaddressed.draft = null;
      if (state.overlay === edit) state.overlay = null;
    },
    refuse: (failure) => {
      draft.sending = false;
      if (failure.code === 'web.unknown_upload') uploadAgain(draft.files);
      if (state.overlay === edit) Object.assign(edit, { failure, places: null });
      else addProblem(`The message to ${inRoom(place)} was not sent. Your text is kept`, failure);
    },
  });
}

function routeView(edit) {
  const { draft } = unaddressed;
  if (!draft) return null;
  const failure = edit.failure && h('div', { key: 'failure', role: 'alert' }, failureLines(edit.failure));
  return edit.places ? placesView(edit, draft) : [
    overlayTitle('New message'),
    note(routerNow().state === 'here' ? 'Your router finds the room and the agent for it, and asks you if it is not clear.' : 'murmur finds the room and the agent for it, and asks you if it is not sure.'),
    failure,
    ...writeView(edit, draft),
  ];
}

function writeView(edit, draft) {
  const isBusy = edit.isLooking || draft.sending;
  const send = () => findPlace(edit);
  const label = (edit.isLooking && 'Looking for who gets it') || (draft.sending ? 'Sending' : 'Send');
  return [
    h('div', { key: 'write', class: 'well composer routing' },
      h('textarea', {
        id: 'route-text', rows: 5, placeholder: 'What should be done?', 'aria-label': 'What should be done?', value: draft.text, readonly: isBusy,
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
      }),
      draftFiles(draft, isBusy)),
    permission(draft, draw),
    h('div', { key: 'actions', class: 'line ends' },
      button('Attach files', () => pickFiles((files) => {
        addFiles(draft, files);
        draw();
      }), { icon: 'PAPERCLIP', blocked: isBusy && 'It is being sent' }),
      button(label, send, { icon: 'PAPER_PLANE_RIGHT', look: 'primary', blocked: whyNotRoute(edit, draft) })),
  ];
}

// Who could get it, the best first.
function placesView(edit, draft) {
  const { places, why } = edit;
  edit.onkey = (event) => {
    if (!edit.places || !isPlain(event)) return false;
    const by = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (by) {
      edit.chosen = Math.min(Math.max(edit.chosen + by, 0), places.length - 1);
      wantFocus(`place-${edit.chosen}`);
    // Enter on a button does what the button says.
    } else if (event.key === 'Enter' && document.activeElement.id === `place-${edit.chosen}`) {
      sendTo(edit, places[edit.chosen]);
    } else return false;
    return true;
  };
  const words = draft.text.trim() || plural(draft.files.length, 'file', 'files');
  return [
    overlayTitle('Who gets it?'),
    why && h('div', { key: 'why', role: 'alert' }, failureLines(why)),
    note(why ? 'Nothing was sent. Choose who gets it.' : 'murmur is not sure, so nothing was sent yet. Choose who gets it.'),
    faint(oneLine(words, 200)),
    h('div', { key: 'places', class: 'lines rows', role: 'group', 'aria-label': 'Who could get it' }, places.map((place, index) => placeRow(edit, draft, place, index))),
    h('div', { key: 'actions', class: 'line ends' },
      button('Back', () => {
        edit.places = null;
        wantFocus('route-text');
      }, { blocked: draft.sending && 'It is being sent' }),
      button('Someone else', () => openOverlay({ ...finder('write'), given: (to) => giveDraft(to, draft) }), { icon: 'MAGNIFYING_GLASS', blocked: draft.sending && 'It is being sent' })),
  ];
}

function placeRow(edit, draft, place, index) {
  const { to, room_name: room, project, leads } = place;
  const about = [room, project, leads && 'lead'].filter(Boolean).join(' · ');
  return row({ key: `place ${index}`, id: `place-${index}`, selected: index === edit.chosen, onfocus: () => {
    edit.chosen = index;
    draw();
  }, name: `Send to ${at(to)}, ${about}`, 'aria-disabled': draft.sending ? 'true' : null }, () => sendTo(edit, place),
    icon(leads ? 'CROWN' : 'ROBOT', 18, leads ? 'lead' : 'agent'), h('span', { class: 'lines grow' }, word(at(to), 'medium'), faint(about)));
}

// What was written becomes the draft for whom the Human chose.
function giveDraft(to, { text, files, askEach }) {
  const draft = draftFor(to);
  talk.drafts.set(to, { ...draft, text: [draft.text.trimEnd(), text].filter(Boolean).join('\n\n'), files: [...draft.files, ...files], askEach: draft.askEach || askEach });
  unaddressed.draft = null;
}

Object.assign(CARD_TEXTS, {
  // Another room is named where the result is told.
  routed: [({ place }) => `The message to ${at(place.to)} was not sent. Your text is kept`, (action) => `Sent to ${isAway(action) ? at(action.place.to) : inRoom(action.place)}`],
});
