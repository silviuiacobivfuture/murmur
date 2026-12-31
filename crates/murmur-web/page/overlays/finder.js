// Finds a view, agent or group by typing part of its name.

const FOUND_HEIGHT = 46;

// The purpose is `go`, `write` or `files`, which are then sent.
const finder = (purpose, files = []) => ({ kind: 'finder', purpose, files, query: '', selected: 0 });

function finderView(overlay) {
  const { purpose, files } = overlay;
  const title = { go: 'Go to', write: 'New message', files: `Send ${plural(files.length, 'file', 'files')} to` }[purpose];
  const hint = purpose === 'go' ? 'View, agent or @group' : 'Agent, agent@machine or @group';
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

// Entries are { view }, { to }, { layout }, { clipboard } or { router }.
function find({ purpose, query, given }) {
  const found = [];
  if (purpose === 'go') {
    found.push(...VIEWS.filter(([view]) => contains(query, view, ...formerly(view))).map(([view, glyph]) => ({ view, glyph })));
  }
  const [other] = LAYOUTS.find(([name]) => (name === 'herdr') !== layout.isOpen);
  if (purpose === 'go' && query.trim() && contains(query, `layout: ${other}`)) found.push({ layout: other });
  if (purpose === 'files' && contains(query, 'shared clipboard')) found.push({ clipboard: true });
  const known = recipients().filter((to) => contains(query, to, titleOf(to)));
  // An agent that is not listed can still be written to by address. A group that
  // does not exist would reach nobody.
  const typed = query.trim().toLowerCase();
  const isNew = !isGroup(typed) && typed.includes('@') && isRecipient(typed);
  if (isNew && !known.includes(typed) && !isRemoved(typed)) known.push(typed);
  // What begins with the letters is the likely one.
  const begins = (to) => !typed || [to, titleOf(to)].some((text) => text.toLowerCase().startsWith(typed));
  found.push(...known.filter(begins), ...known.filter((to) => !begins(to)));
  // A name that was typed is meant, so whoever has it comes first then.
  // The layout herdr has only the finder that goes somewhere.
  if ((purpose !== 'go' || layout.isOpen) && !given) found.splice(typed ? found.length : 0, 0, { router: true });
  return found.map((one) => (typeof one === 'string' ? { to: one } : one));
}

function foundRow(overlay, target, selected, css) {
  const [glyph, tone, name, about] = describeFound(target);
  return row({
    key: `${target.view || target.to || target.layout || (target.router ? 'router' : 'clipboard')}`, height: FOUND_HEIGHT - 2, selected, name: [name, target.to, about].filter((text, index, all) => text && all.indexOf(text) === index).join(', '), css,
  }, () => choose(overlay, target), icon(glyph, 18, tone), target.to && agentAt(target.to) ? agentName(target.to, { full: true }) : word(name, 'medium'), faint(about),
  selected && !isTouch.matches && [h('span', { class: 'grow' }), keys('Enter')]);
}

function describeFound({ view, glyph, to, layout: other, router }) {
  if (router) return ['TREE_STRUCTURE', 'accent', 'Let murmur choose', 'Finds the room and agent for your words'];
  if (other) return ['STACK', 'plain', `Layout: ${other}`, other === 'herdr' ? 'Several agents side by side' : 'The usual page'];
  if (view) return [glyph, 'plain', view, 'View'];
  if (!to) return ['CLIPBOARD_TEXT', 'plain', 'Shared clipboard', 'Every machine in the room can then save them'];
  if (isGroup(to)) return ['USERS_THREE', 'plain', to, aboutGroup(to)];
  const found = agentAt(to);
  if (!found) return ['ROBOT', 'plain', to, 'Not in the list of agents'];
  const mark = agentLook(found.machine, found.agent);
  return [mark.icon, mark.tone, titleOf(to), [ofHuman(otherOf(found.machine)).trim(), mark.word].filter(Boolean).join(' · ')];
}

function choose(overlay, { view, to, layout: other, router }) {
  const { files, purpose, given, query } = overlay;
  state.overlay = null;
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
  if (other) setLayout(other);
  else if (view) openView(view);
  else if (!to) shareFiles(files);
  else if (files.length) attach(to, files);
  else if (purpose === 'go') openAgent(to);
  else openConversation(to);
}

function stepFinder(overlay, by) {
  overlay.selected = Math.min(Math.max(overlay.selected + by, 0), overlay.count - 1);
  reveal('found', FOUND_HEIGHT, overlay.selected);
  draw();
}
