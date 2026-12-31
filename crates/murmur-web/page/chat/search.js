// Search in the open conversation, over what is loaded. More of it can be fetched.

// The letters that are looked for, as they are compared.
const findNow = () => (talk.find && talk.find.trim().length > 1 ? talk.find.trim().toLowerCase() : '');

function foundIn(who) {
  const find = findNow();
  return find ? entriesOf(who).filter(({ message }) => contains(find, message.text, ...message.attachments.map(({ name }) => name))) : [];
}

function openFind() {
  if (!talk.selected) return false;
  if (typeof talk.find !== 'string') talk.find = '';
  wantFocus('find-here');
  return true;
}

function closeFind() {
  Object.assign(talk, { find: null, found: null });
  wantFocus('messages');
  return true;
}

function stepFind(by) {
  const all = foundIn(talk.selected);
  if (!all.length) return;
  const place = all.findIndex(({ key }) => key === talk.found);
  const next = place < 0 ? all.length - 1 : (place + by + all.length) % all.length;
  jumpTo(all[next].key);
}

function findBar(who) {
  if (typeof talk.find !== 'string') return null;
  const all = foundIn(who);
  const place = all.findIndex(({ key }) => key === talk.found);
  const [first] = log.sorted;
  const isAsked = Boolean(findNow());
  const said = !isAsked ? 'At least two letters' : all.length ? `${place < 0 ? all.length : `${place + 1} of ${all.length}`}` : 'Nothing found';
  return h('div', { key: 'find', class: 'find', role: 'search', onkeydown: (event) => {
    if (event.key === 'Escape') closeFind();
    else if (event.key === 'Enter' && event.target.id === 'find-here') stepFind(event.shiftKey ? 1 : -1);
    else return;
    event.preventDefault();
    event.stopPropagation();
  } },
  h('div', { class: 'line' }, field('find-here', 'Search in this conversation', talk.find, (value) => { Object.assign(talk, { find: value, found: null }); }, { icon: 'MAGNIFYING_GLASS', enterkeyhint: 'search' }),
    iconButton('ARROW_UP', 'The one before (Enter)', () => stepFind(-1), { blocked: all.length ? null : said }),
    iconButton('ARROW_DOWN', 'The next one (Shift+Enter)', () => stepFind(1), { blocked: all.length ? null : said }),
    iconButton('X', 'Close the search', closeFind)),
  h('div', { class: 'line wraps' }, h('span', { class: 'faint', role: 'status' }, said),
    isAsked && hasOlder() && first && button(log.loading ? 'Looking further back' : `Searched back to ${dayName(first.timestamp.millis)}. Look further back`, loadOlder, { small: true, blocked: blocked() || (log.loading ? 'It is loading' : null) })));
}
