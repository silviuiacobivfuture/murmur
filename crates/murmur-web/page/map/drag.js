// Dragging an agent: with the mouse at once, with a finger after a long press. The places
// for it then come up at the bottom. Whoever drops it is asked first, so nothing is lost.

const LONG_PRESS = 380;
const MOUSE_STARTS = 6;
const FINGER_SLIPS = 10;
let held = null;

// `from` is anything that shows an agent.
function pressAgent(event, from) {
  if (event.button !== 0 || held || state.overlay || layout.isOpen) return;
  const who = from.getAttribute('data-drop');
  if (!agentAt(who)) return;
  held = { who, from, id: event.pointerId, isTouch: event.pointerType !== 'mouse', x: event.clientX, y: event.clientY, since: event.timeStamp, isLifted: false, hasMoved: false, over: null, timer: null };
  if (held.isTouch) held.timer = setTimeout(liftAgent, LONG_PRESS);
  for (const [name, does] of HOLDS) document.addEventListener(name, does, { capture: true, passive: false });
}

const HOLDS = [
  ['pointermove', moveHeld], ['pointerup', dropAgent], ['pointercancel', () => letGo()],
  ['touchmove', (event) => { if (held && held.isLifted) event.preventDefault(); }],
  ['keydown', (event) => {
    if (!held || !held.isLifted || event.key !== 'Escape') return;
    event.preventDefault();
    event.stopPropagation();
    letGo();
  }],
];

// By the clock of the screen, because the timer comes late on a device that is busy.
const hasRested = (event) => held.isTouch && event.timeStamp - held.since >= LONG_PRESS;

function liftAgent() {
  clearTimeout(held.timer);
  held.isLifted = true;
  if (held.isTouch && navigator.vibrate) navigator.vibrate(12);
  hideTip();
  state.menu = null;
  document.body.classList.add('is-dragging');
  drawDock();
  say(`${titleOf(held.who)} is lifted. Drop it on a room. Escape puts it back.`);
}

function moveHeld(event) {
  if (!held || event.pointerId !== held.id) return;
  const far = Math.hypot(event.clientX - held.x, event.clientY - held.y);
  if (!held.isLifted) {
    if (held.isTouch) {
      // Several moves can come as one. The first that went far tells how long it rested.
      const { x, y } = held;
      const left = [...(event.getCoalescedEvents ? event.getCoalescedEvents() : []), event].find((one) => Math.hypot(one.clientX - x, one.clientY - y) > FINGER_SLIPS);
      if (!left) return;
      if (hasRested(left)) liftAgent();
      else letGo();
    } else if (!event.buttons) letGo();
    else if (far > MOUSE_STARTS) liftAgent();
    if (!held || !held.isLifted) return;
  }
  event.preventDefault();
  if (far > FINGER_SLIPS) held.hasMoved = true;
  held.at = [event.clientX, event.clientY];
  const place = document.elementsFromPoint(event.clientX, event.clientY).map((one) => one.closest('[data-room], [data-project]')).find(Boolean) || null;
  const over = place && (place.dataset.room ? `room ${place.dataset.room}` : `project ${place.dataset.project}`);
  if (over !== held.over) {
    held.over = over;
    drawDock();
  } else placeGhost();
  scrollDock(event.clientY);
}

// The list can be longer than the screen.
function scrollDock(y) {
  const list = document.getElementById('dock-places');
  if (!list) return;
  const { top, bottom } = list.getBoundingClientRect();
  if (y > bottom - 28) list.scrollTop += 10;
  else if (y > top && y < top + 28) list.scrollTop -= 10;
}

function letGo() {
  if (!held) return;
  clearTimeout(held.timer);
  held = null;
  for (const [name, does] of HOLDS) document.removeEventListener(name, does, { capture: true });
  document.body.classList.remove('is-dragging');
  const dock = document.getElementById('dock');
  if (dock) dock.remove();
  document.querySelectorAll('.map-room.target').forEach((one) => one.classList.remove('target'));
}

function dropAgent(event) {
  if (!held || event.pointerId !== held.id) return;
  const { who, over, isLifted, hasMoved, isTouch } = held;
  const isPress = isLifted || hasRested(event);
  letGo();
  if (!isPress) return;
  event.preventDefault();
  // The press that ends here is no click.
  const stop = (click) => {
    click.preventDefault();
    click.stopPropagation();
  };
  document.addEventListener('click', stop, { capture: true, once: true });
  setTimeout(() => document.removeEventListener('click', stop, { capture: true }), 50);
  const found = agentAt(who);
  if (!found) return;
  if (!over) {
    if (isTouch && !hasMoved) agentMenu(who, { left: event.clientX, right: event.clientX, top: event.clientY, bottom: event.clientY });
    return;
  }
  const [kind, id] = [over.slice(0, over.indexOf(' ')), over.slice(over.indexOf(' ') + 1)];
  const [target] = placesFor(found, who).filter((one) => one.kind === kind && one.id === id);
  if (!target || target.why) return;
  if (kind === 'room') openMove(who, id);
  else giveProject(who, id);
}

// Where it can go. What is not possible stays in the list and says why.
function placesFor(found, who) {
  const { projects, tasks } = roomNow();
  const { project = null } = workOf(who) || {};
  return [
    ...rooms().filter((room) => !room.is_shown).map((room) => ({ kind: 'room', id: room.id, name: room.name, mark: markOf(room), glyph: 'STACK', why: whyNotTo(found, room) })),
    ...(tasks && !guest() && !found.machine.is_foreign && !isLead(who) ? projects.map(({ key, name }) => ({ kind: 'project', id: key, name: key, about: oneLine(name, 60), glyph: 'CHECKS', why: key === project ? 'It is in it now' : null })) : []),
  ];
}

function drawDock() {
  const found = agentAt(held.who);
  if (!found) return letGo();
  let dock = document.getElementById('dock');
  if (!dock) {
    dock = h('div', { id: 'dock' });
    document.body.append(dock);
  }
  const all = placesFor(found, held.who);
  const title = titleOf(held.who);
  const group = (kind, label) => {
    const some = all.filter((one) => one.kind === kind);
    return some.length > 0 && h('div', { key: kind, class: 'lines' }, h('p', { class: 'medium' }, label), h('div', { class: 'dock-list' }, some.map(dockPlace)));
  };
  show(dock, h('div', { key: 'places', id: 'dock-places' },
    group('room', `Move ${title} to`), !all.some(({ kind }) => kind === 'room') && note(`${onlyRoom()}. Make one under Rooms, and then you can move agents.`),
    group('project', 'Or give it a project'), h('p', { key: 'help', class: 'small soft' }, held.isTouch ? 'Let go anywhere else to leave it here.' : 'Let go anywhere else, or press Esc, to leave it here.')),
  h('div', { key: 'ghost', id: 'ghost' }, icon('ROBOT', 18, 'own'), word(title, 'medium')));
  placeGhost();
  document.querySelectorAll('.map-room').forEach((one) => one.classList.toggle('target', held.over === `room ${one.dataset.room}`));
  return dock;
}

const dockPlace = ({ kind, id, name, mark, about, glyph, why }) => h('div', {
  key: id, class: `dock-place ${why ? 'cannot' : ''} ${held.over === `${kind} ${id}` ? 'target' : ''}`, [`data-${kind}`]: id,
}, icon(glyph, 20, mark ? 'guest' : 'plain'), h('span', { class: 'lines grow' }, word(name, 'medium'), (why || mark || about) && h('span', { class: `small ${!why && mark ? 'guest' : 'soft'}` }, why || mark || about)));

function placeGhost() {
  const [x, y] = held.at || [held.x, held.y];
  const ghost = document.getElementById('ghost');
  // Above a finger, which would cover it.
  if (ghost) ghost.style.transform = `translate(${Math.min(x + 10, innerWidth - ghost.offsetWidth - 8)}px, ${held.isTouch ? y - 60 : y + 12}px)`;
}

// What can be done with an agent, where it is shown. Also a right click opens it.
function agentMenu(who, place) {
  const found = agentAt(who);
  if (!found) return;
  const does = { open: () => openAgent(who), write: () => openConversation(who), move: () => openMove(who) };
  state.menu = {
    id: 'agent-menu', at: place, label: `More for ${who}`, isActions: true, choose: (what) => does[what](), options: [
      ['open', 'Open', 'What it did, and how it is set.', 'WRENCH'],
      ['write', 'Write to it', 'Its messages.', 'CHAT_TEXT'],
      ['move', 'Move to a room', 'You see first what changes.', 'STACK', theirs(found.machine) || onlyRoom()],
    ],
  };
  wantFocus('menu-0');
}

// The change says itself what it does, and asks if something needs a yes.
function giveProject(who, key) {
  const { id, review = null } = roomNow().projects.find((one) => one.key === key);
  const { project: before = null } = workOf(who) || {};
  const open = openTasks().filter(({ project }) => project === before).length;
  const isLast = before && open > 0 && inGroup(groupOfKey(before)).length === 1;
  propose({ change: 'work', agent: address(who), project: { id, key, review } }, {
    warn: isLast && `It is the last agent of ${before}. ${plural(open, 'open task has', 'open tasks have')} no agent here then.`,
  });
}
