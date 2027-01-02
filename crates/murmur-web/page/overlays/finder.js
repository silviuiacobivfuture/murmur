// The palette: finds a view, an agent or group, a room, a machine or something to
// do (see `actions.js`) by typing part of its name.

const FOUND_HEIGHT = 50;

// The purpose is `go`, `write` or `files`, which are then sent.
const finder = (purpose, files = []) => ({ kind: 'finder', purpose, files, query: '', selected: 0 });

function finderView(overlay) {
  const { purpose, files } = overlay;
  const title = { go: 'Find anything', write: 'New message', files: `Send ${plural(files.length, 'file', 'files')} to` }[purpose];
  const hint = purpose === 'go' ? 'Agent, room, machine or action' : 'Agent, agent@machine or @group';
  const found = find(overlay);
  overlay.count = found.length;
  overlay.selected = Math.min(overlay.selected, Math.max(found.length - 1, 0));
  overlay.submit = () => { if (found[overlay.selected]) choose(overlay, found[overlay.selected]); };
  return [
    overlayTitle(title),
    field('finder', hint, overlay.query, (value) => {
      overlay.query = value;
      overlay.selected = 0;
    }, { icon: 'MAGNIFYING_GLASS', enterkeyhint: 'go' }),
    missingFrom(overlay, found),
    found.length > 0 && foundList(overlay, found),
  ];
}

function foundList(overlay, found) {
  const list = longList('found', FOUND_HEIGHT, found, (target, css) => foundRow(overlay, target, target === found[overlay.selected], css));
  list.setAttribute('class', 'scroll long found');
  list.style.setProperty('--tall', `${found.length * FOUND_HEIGHT}px`);
  list.isStyled = true;
  return list;
}

// Says why there is no agent to choose, where one was looked for.
function missingFrom({ purpose, query }, found) {
  const missing = whatIsMissing(query, found.filter(({ to }) => to).map(({ to }) => to));
  const isNeeded = !found.some(({ router }) => !router) || (purpose !== 'go' && missing && !missing.name);
  return isNeeded && missing && explainMissing(missing);
}

// Who is used to the former name of a view finds it by that.
const formerly = (view) => [...FORMER].filter(([, name]) => name === view).map(([old]) => old);

// The views that can be opened by their name, each with its icon.
const placesToGo = () => [...VIEWS, ...[...SHARED].flatMap(([tab, views]) => views.filter((view) => view !== tab).map((view) => [view, 'ARROWS_DOWN_UP']))];

// Entries are { view }, { to }, { room }, { machine }, { action }, { layout },
// { clipboard } or { router }.
function find({ purpose, query, given }) {
  const typed = query.trim().toLowerCase();
  // What begins with the letters is the likely one, then what has a word that does.
  const rank = (...texts) => {
    const all = texts.map((text) => text.toLowerCase());
    if (!typed || all.some((text) => text.startsWith(typed))) return 0;
    return all.some((text) => text.includes(` ${typed}`)) ? 1 : 2;
  };
  const sorted = (list) => list.map((one, index) => [one, index]).sort(([a, i], [b, j]) => a.rank - b.rank || i - j).map(([one]) => one);
  const agents = recipients().filter((to) => contains(query, to, titleOf(to))).map((to) => ({ to, rank: rank(to, titleOf(to)) }));
  // An agent that is not listed can still be written to by address. A group that
  // does not exist would reach nobody.
  const isNew = !isGroup(typed) && typed.includes('@') && isRecipient(typed);
  if (isNew && !agents.some(({ to }) => to === typed) && !isRemoved(typed)) agents.push({ to: typed, rank: 0 });
  if (purpose !== 'go') {
    const found = sorted(agents);
    if (purpose === 'files' && contains(query, 'shared clipboard')) found.unshift({ clipboard: true });
    // A name that was typed is meant, so whoever has it comes first then.
    if (!given) found.splice(typed ? found.length : 0, 0, { router: true });
    return found;
  }
  const [other] = LAYOUTS.find(([name]) => (name === 'herdr') !== layout.isOpen);
  const all = [
    ...placesToGo().filter(([view]) => contains(query, nameOfView(view), view, ...formerly(view))).map(([view, glyph]) => ({ view, glyph, rank: rank(nameOfView(view), view, ...formerly(view)) })),
    ...agents,
    ...rooms().filter(({ name }) => contains(query, name, 'room')).map((room) => ({ room, rank: rank(room.name) })),
    ...machines().filter(({ name }) => contains(query, name, 'machine')).map((machine) => ({ machine, rank: rank(machine.name) })),
    ...actionsNow().filter(({ name, words }) => contains(query, name, words)).map((action) => ({ action, rank: rank(action.name) })),
    ...(typed && contains(query, `layout: ${other}`) ? [{ layout: other, rank: 1 }] : []),
  ];
  const found = typed ? sorted(all) : all;
  // The layout herdr has only the finder that goes somewhere.
  if (layout.isOpen) found.splice(typed ? found.length : 0, 0, { router: true });
  // Last, since Enter takes the first: what was typed may be in a text, and not a name.
  if (typed.length > 1) found.push({ all: query.trim() });
  return found;
}

const keyOfFound = ({ view, to, room, machine, action, layout: other, router, all }) => view || (all && 'all') || to || (room && `room ${room.id}`) || (machine && `machine ${machine.name}`)
  || (action && action.name) || other || (router ? 'router' : 'clipboard');

function foundRow(overlay, target, selected, css) {
  const [glyph, tone, name, about] = describeFound(target);
  return row({
    key: keyOfFound(target), height: FOUND_HEIGHT - 2, selected, name: [name, target.to, about].filter((text, index, all) => text && all.indexOf(text) === index).join(', '), css,
  }, () => choose(overlay, target), icon(glyph, 18, tone), target.to && agentAt(target.to) ? agentName(target.to, { full: true }) : word(name, 'medium'), faint(about),
  h('span', { class: 'grow' }), !isTouch.matches && !isPhone() && (selected ? keys('Enter') : target.action && target.action.keys && keys(...partsOfPress(target.action.keys.split(' ')[0]))));
}

function describeFound({ view, glyph, to, room, machine, action, layout: other, router, all }) {
  if (all) return ['MAGNIFYING_GLASS', 'accent', `Look for “${oneLine(all, 40)}”`, 'In messages, tasks and files'];
  if (action) return [action.glyph, 'accent', action.name, ''];
  if (room) return ['STACK', markOf(room) ? 'guest' : 'plain', room.name, `Room, ${markOf(room) || onlineOf(room)}`];
  if (machine) return [machine.is_this ? 'DESKTOP' : 'LAPTOP', 'plain', machine.name, `Machine, ${machine.online ? 'online' : 'offline'}`];
  if (router) return ['TREE_STRUCTURE', 'accent', 'Let murmur choose', 'Finds the room and agent for your words'];
  if (other) return ['STACK', 'plain', `Layout: ${other}`, other === 'herdr' ? 'Several agents side by side' : 'The usual page'];
  if (view) return [glyph, 'plain', nameOfView(view), 'View'];
  if (!to) return ['CLIPBOARD_TEXT', 'plain', 'Shared clipboard', 'Every machine in the room can then save them'];
  if (isGroup(to)) return ['USERS_THREE', 'plain', to, aboutGroup(to)];
  const found = agentAt(to);
  if (!found) return ['ROBOT', 'plain', to, 'Not in the list of agents'];
  const mark = agentLook(found.machine, found.agent);
  const look = lookOf(to);
  return [look.icon, `who-sign ${look.paint}`, titleOf(to), [ofHuman(otherOf(found.machine)).trim(), mark.word].filter(Boolean).join(' · ')];
}

function choose(overlay, { view, to, room, machine, action, layout: other, router, all }) {
  const { files, purpose, given, query } = overlay;
  state.overlay = null;
  if (all) {
    openSeekView(all);
    return;
  }
  if (router) {
    withScript(lazy, ({ routeEdit }) => {
      openOverlay(routeEdit());
      // What was typed is the message if nobody has this name.
      if (!unaddressed.draft.text && overlay.count === 1) unaddressed.draft.text = query.trim();
      if (files.length) addFiles(unaddressed.draft, files);
      draw();
    });
    return;
  }
  if (given) given(to);
  if (action) action.run();
  else if (room) openRoom(room.id);
  else if (machine) openMachine(machine.name);
  else if (other) setLayout(other);
  else if (view) openView(view);
  else if (!to) shareFiles(files);
  else if (files.length) attach(to, files);
  else if (purpose === 'go') openAgent(to);
  else openConversation(to);
}

function stepFinder(overlay, by) {
  overlay.selected = Math.min(Math.max(overlay.selected + by, 0), overlay.count - 1);
  reveal('found', overlay.selected * FOUND_HEIGHT, FOUND_HEIGHT);
  draw();
}
