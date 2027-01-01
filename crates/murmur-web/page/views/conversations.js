// Messages by agent and group, with the list of conversations beside them.

// Below this width the list and the messages are shown one at a time.
const SPLIT = 620;
const CONVERSATION_HEIGHT = 58;

// Of all rooms, since Home shows what waits in each of them.
const notes = new Map();

const newTalk = () => ({
  selected: null,
  // Whether the conversation was opened from another view, to go back there.
  direct: false,
  filter: '',
  // Whether the list shows those too of whom only messages are left.
  withRemoved: false,
  // By recipient: { text, files, reply, sending, askEach }.
  drafts: new Map(),
  // By message or question: what the Human adds to the answer.
  notes,
  // Messages that are shown in full.
  expanded: new Set(),
  // How many of the latest messages can be scrolled to.
  shown: 60,
  // The first new message when it was opened, and how many were.
  fresh: null,
  // Whether its end is out of sight, and the message to go to next.
  away: false,
  jump: null,
  // What is looked for, and the message that was found.
  find: null,
  found: null,
  // Messages that something is done with now.
  busy: new Set(),
  // Names that are offered while one writes.
  names: null,
  isRestored: false,
  ...newCards(),
});
const talk = newTalk();

const isTouch = matchMedia('(pointer: coarse)');
// On a phone the field, or the keyboard, would cover what one wants to read.
const mayFocus = () => !isTouch.matches && !isPhone();
const isSplit = () => viewWidth() >= SPLIT;

function selectConversation(who) {
  if (talk.selected !== who) {
    talk.expanded.clear();
    Object.assign(talk, { shown: STEP, fresh: null, away: false, jump: null, find: null, found: null, names: null });
  }
  talk.selected = who;
}

function openConversation(who) {
  talk.direct = state.view !== 'Messages';
  openView('Messages');
  state.overlay = null;
  selectConversation(who);
  if (who && mayFocus()) wantFocus('composer');
  draw();
}

function renameTalk(change) {
  if (talk.selected) talk.selected = change(talk.selected);
  const drafts = new Map();
  for (const [to, draft] of talk.drafts) {
    const other = drafts.get(change(to));
    if (!other || isEmptyDraft(other)) drafts.set(change(to), draft);
    else {
      other.text = `${other.text}\n${draft.text}`;
      other.files.push(...draft.files);
    }
  }
  talk.drafts = drafts;
}

function conversationsView() {
  const split = isSplit();
  // The most recent conversation is the likely one.
  const latest = split && !talk.selected && sorted.threads.find(({ who }) => !isRemoved(who) && !isTakenAway(who));
  if (latest) selectConversation(latest.who);
  const { selected } = talk;
  if (!split) {
    return selected
      ? conversation(selected, true)
      : h('div', { key: 'list', class: 'fills' }, conversationList());
  }
  return h('div', { key: 'split', class: 'split' },
    h('div', { class: 'fills conversations' }, conversationList()),
    selected ? conversation(selected, false) : h('div', { class: 'fills' }, empty('CHAT_TEXT', 'No messages yet', allAgents().length
      ? 'To write the first one, choose an agent or group. Messages between agents appear here too.'
      : 'You can write the first one as soon as an agent has joined.')));
}

// Conversations with messages first, then everybody else. At the end those whose
// agent or group does not exist any more, behind a line that is their number.
function conversationLines() {
  let all = sorted.threads.map((thread) => thread.who);
  all.push(...recipients().filter((who) => !sorted.byName.has(who)));
  all = all.filter((who) => !isTakenAway(who));
  if (talk.filter.trim()) all = all.filter((who) => contains(talk.filter, who, titleOf(who)));
  const removed = all.filter(isRemoved);
  if (!removed.length) return all;
  return [...all.filter((who) => !removed.includes(who)), removed.length, ...(talk.withRemoved ? removed : [])];
}
const listedConversations = () => conversationLines().filter(isNaN);

// Alt with the arrow keys moves through the conversations.
function stepConversation(by) {
  const all = listedConversations();
  const place = all.indexOf(talk.selected);
  const next = place < 0 ? 0 : place + by;
  if (!all[next]) return;
  openConversation(all[next]);
  reveal('conversations', CONVERSATION_HEIGHT, conversationLines().indexOf(all[next]));
}

function conversationList() {
  const all = conversationLines();
  const listed = listedConversations();
  const missing = whatIsMissing(talk.filter, listed);
  // What was looked for may be among the removed ones.
  const isAmongRemoved = missing && missing.name && all.length > listed.length;
  return [
    // Beside the messages there is no room for the word.
    header('Chats', '', newMessage(isSplit() || isNarrow())),
    // A phone needs the room for the list, as long as that is short.
    (!isPhone() || talk.filter || all.length > 12) && field('conversation-filter', 'Find by name', talk.filter, (value) => { talk.filter = value; }, { icon: 'MAGNIFYING_GLASS' }),
    sharedPart('sharedRows'),
    missing && !isAmongRemoved && explainMissing(missing),
    all.length > 0 && longList('conversations', CONVERSATION_HEIGHT, all, conversationRow),
  ];
}

function removedRow(count, css) {
  const title = `Removed agents (${count})`;
  return row({ key: 'removed', height: CONVERSATION_HEIGHT - 8, name: title, css }, () => {
    talk.withRemoved = !talk.withRemoved;
    draw();
  },
  icon('CARET_UP_DOWN', 18, 'plain'),
  h('span', { class: 'lines grow' }, h('span', { class: 'cut medium' }, title),
    faint(talk.withRemoved ? 'Close the list' : 'Their messages are still here')));
}

function conversationRow(who, css) {
  if (typeof who === 'number') return removedRow(who, css);
  const title = titleOf(who);
  const all = sorted.byName.get(who) || [];
  const last = all.at(-1);
  const news = last && !(talk.selected === who && isSplit() && !talk.away) ? unreadOf(who, all).length : 0;
  const [glyph, tone] = conversationIcon(who);
  // On a phone the machine is below, where it takes no room from the title. So is
  // a whole address beside a title.
  const place = placeOfName(who);
  const isBelow = place && (place.agent ? place.agent !== title : isPhone());
  const name = `${title}, ${who}`;
  return row({
    key: who, height: CONVERSATION_HEIGHT - 8, selected: talk.selected === who, name, tip: name, css,
  }, () => openConversation(who),
  icon(glyph, 18, tone),
  h('span', { class: 'lines grow' },
    h('span', { class: 'line' }, isBelow ? h('span', { class: 'cut medium grow' }, title) : agentName(who, { grow: true }),
      last && h('span', { class: 'faint' }, when(last.item.timestamp.millis))),
    h('span', { class: 'line preview' }, isBelow && placeMark(place), faint(conversationPreview(who, last)), news > 0 && h('span', { class: 'count news', 'aria-label': `${news} new` }, news > 99 ? '99+' : news))));
}

function conversationPreview(who, last) {
  const draft = talk.drafts.get(who);
  if (draft && !isEmptyDraft(draft)) return `Draft: ${oneLine(draft.text, 80) || plural(draft.files.length, 'file', 'files')}`;
  if (!last) return 'No messages yet';
  const author = authorOf(last.item, last.message);
  const { text, attachments, subagent } = last.message;
  const body = (subagent ? 'To a subagent: ' : '') + (oneLine(text, 80) || plural(attachments.length, 'file', 'files'));
  if (!author) return `${otherAuthor(last.item) || ownAuthor(last.item)}: ${body}`;
  return author === who ? body : `${nameIn(author)}: ${body}`;
}

function conversationIcon(who) {
  if (isGroup(who)) return ['USERS_THREE', 'plain'];
  const found = agentAt(who);
  if (!found) return ['ROBOT', 'plain'];
  const mark = agentLook(found.machine, found.agent);
  return [mark.icon, mark.tone];
}

function conversation(who, alone) {
  const title = titleOf(who);
  return h('div', { key: `with ${who}`, class: 'fills' },
    h('header', { class: 'line head' },
      alone && iconButton('ARROW_LEFT', 'Back', goBack),
      isPhone() ? h('span', { class: 'lines grow' }, h('h1', { class: 'cut title' }, title), h('span', { class: 'line talk-state' }, conversationAbout(who), placeOfName(who) && placeMark(placeOfName(who))))
        : [agentName(who, { kind: 'title', tag: 'h1', full: !alone, grow: true }), conversationAbout(who)],
      iconButton('MAGNIFYING_GLASS', 'Search in this chat', () => withScript(chat, ({ openFind }) => openFind()), { tip: 'Search here (F)' }),
      !isGroup(who) && agentAt(who) && button('Its work', () => openAgent(who), { icon: 'WRENCH', bareIcon: alone, 'aria-label': `See the work of ${title}`, tip: 'What it did (V)' }), talkMenu(who)),
    // A phone has room for the messages only. The page of the agent tells the rest.
    !isPhone() && whereIs(who, alone),
    chat.made && chat.made.findBar(who),
    lateView(chat, 'messageList', who),
    chat.made && chat.made.jumpButton(who),
    composer(who));
}

// What a tooltip in the overview says, for those who have no mouse.
// Where the list is hidden, the address is here too: the title needs its room.
function whereIs(who, alone) {
  const found = !isGroup(who) && agentAt(who);
  const running = found ? subagentsOf(found.machine, found.agent.name) : [];
  const about = [alone && !isGroup(who) && !(placeOfName(who) || {}).agent && titleOf(who) !== address(who).agent && who, ...(found ? placeOf(who, found.agent) : []), running.length && `Subagents: ${subagentSummary(running)}`].filter(Boolean);
  return about.length > 0 && h('p', { key: 'about', class: 'faint about' }, about.join(' · '));
}

// Who is on the other side right now.
function conversationAbout(who) {
  if (isGroup(who)) return button(plural(inGroup(who).length, 'agent', 'agents'), () => openPart('agents'), { icon: 'USERS_THREE', tip: aboutGroup(who) });
  const found = agentAt(who);
  if (!found) return badge('WARNING', 'Not enabled now', 'warn');
  const mark = agentLook(found.machine, found.agent);
  return [humanBadge(found.machine), badge(mark.icon, mark.word, mark.tone)];
}
