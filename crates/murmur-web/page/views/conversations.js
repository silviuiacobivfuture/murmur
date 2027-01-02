// Messages by agent and group, with the list of conversations beside them.

// Below this width the list and the messages are shown one at a time.
const SPLIT = 620;
// Three lines. What belongs to the removed agents has one.
const heightOfTalk = (who) => (HEADS[who] ? 36 : who.of ? (who.one ? 56 : 40) : typeof who === 'number' || isRemoved(who) ? 48 : 80);

// Of all rooms, since Home shows what waits in each of them.
const notes = new Map();

const newTalk = () => ({
  selected: null,
  // Whether the conversation was opened from another view, to go back there.
  direct: false,
  filter: '',
  // Whether the list shows those too of whom only messages are left.
  withRemoved: false,
  // The chat that was opened although its agent was removed before.
  past: null,
  // Agents whose subagents stand below them.
  unfolded: new Set(),
  // By recipient: { text, files, reply, sending, askEach }.
  drafts: new Map(),
  // By message or question: what the Human adds to the answer.
  notes,
  // Messages that are shown in full.
  expanded: new Set(),
  // Messages of a long exchange between agents that is not folded, and the time of the
  // newest one when the chat was opened.
  spread: new Set(),
  until: 0,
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
    talk.spread.clear();
    Object.assign(talk, { shown: STEP, fresh: null, away: false, jump: null, find: null, found: null, names: null });
  }
  talk.selected = who;
}

function openConversation(who) {
  talk.direct = state.view !== 'Messages';
  openView('Messages');
  state.overlay = null;
  selectConversation(who);
  talk.past = who && isRemoved(who) ? who : null;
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
  // Nobody can write to an agent that was removed, so its chat does not stay open by itself.
  const open = talk.selected;
  if (open && isRemoved(open) && talk.past !== open && isEmptyDraft(talk.drafts.get(open) || { text: '', files: [] })) talk.selected = null;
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
      ? 'To write the first one, choose an agent. Messages between agents appear here too.'
      : 'You can write the first one as soon as an agent has joined.')));
}

// What a part of the list is called, by the line that stands for it.
const HEADS = { '#router': 'Router', '#several': 'To several agents', '#agents': 'Agents' };

// First the chats that reach several agents at once, then each agent: those with messages
// before the others. At the end who does not exist any more, behind a line that is their number.
function conversationLines() {
  let all = sorted.threads.map((thread) => thread.who);
  all.push(...recipients().filter((who) => !sorted.byName.has(who)));
  all = all.filter((who) => !isTakenAway(who));
  if (talk.filter.trim()) all = all.filter((who) => contains(talk.filter, who, titleOf(who)));
  const removed = all.filter(isRemoved);
  const here = all.filter((who) => !removed.includes(who));
  const [several, single] = [here.filter(isGroup), here.filter((who) => !isGroup(who))];
  return [...(several.length ? ['#several', ...several] : []), ...(several.length && single.length ? ['#agents'] : []), ...single.flatMap((who) => [who, ...(latePart(agentScript, 'subagentLines', who) || [])]),
    ...(removed.length ? [removed.length] : []), ...(removed.length && talk.withRemoved ? removed : [])];
}
const listedConversations = () => conversationLines().filter((who) => typeof who === 'string' && !HEADS[who]);

// Alt with the arrow keys moves through the conversations.
function stepConversation(by) {
  const all = listedConversations();
  const place = all.indexOf(talk.selected);
  const next = place < 0 ? 0 : place + by;
  if (!all[next]) return;
  openConversation(all[next]);
  const lines = conversationLines();
  reveal('conversations', topsOf(heightOfTalk, lines)[lines.indexOf(all[next])], heightOfTalk(all[next]));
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
    !talk.filter && routerPart(),
    sharedPart('sharedRows'),
    // Somebody else is in the room.
    humans().length > 1 && latePart(personScript, 'personRows'),
    missing && !isAmongRemoved && explainMissing(missing),
    all.length > 0 && longList('conversations', heightOfTalk, all, conversationRow),
  ];
}

// The one agent that is in no room, so it stands before all rooms have.
function routerPart() {
  const { state: now, is_busy: isBusy, words = '' } = routerNow();
  if (now === 'off') return null;
  const [glyph, tone, name] = isBusy ? ['LIGHTNING', 'good', 'Working'] : ROUTER_STATES[now];
  return h('div', { key: 'router' }, h('h2', { class: 'talks-head small medium soft' }, HEADS['#router']),
    row({ height: 60, name: `Router, ${name}`, tip: words }, () => openView('Router'), icon('TREE_STRUCTURE', 18, 'accent'),
      h('span', { class: 'lines grow' }, word('Router', 'medium'), h('span', { class: 'line preview' }, h('span', { class: `small medium state ${tone}` }, icon(glyph, 14, tone), name), faint('Finds who gets your message')))));
}
const ROUTER_STATES = {
  ready: ['CLOCK', 'plain', 'Waits for you'], starting: ['CLOCK', 'warn', 'Starting'], here: ['CHECK_CIRCLE', 'good', 'Ready'], away: ['WARNING', 'warn', 'Cannot run'],
};

// Opens and closes the list of those who are not in the room any more.
function removedLine(count, css) {
  const title = `Removed agents (${count})`;
  const open = talk.withRemoved;
  return row({ key: 'removed', height: 44, name: title, tip: 'Their messages are still here', 'aria-expanded': String(open), css }, () => {
    talk.withRemoved = !open;
    draw();
  }, icon('CARET_RIGHT', 16, open ? 'plain down' : 'plain'), word(title, 'medium soft'));
}

const lastOf = (who) => (sorted.byName.get(who) || []).at(-1);
const timeOfLast = (last) => last && h('span', { class: 'faint' }, when(last.item.timestamp.millis));

// Smaller than the others and further in, since it belongs to the line above it.
function removedRow(who, css) {
  const { machine } = address(who);
  return row({ key: who, height: 44, selected: talk.selected === who, name: `${who}, removed`, tip: who, drop: who, css: { ...css, 'padding-left': rem(36) } }, () => openConversation(who),
    icon(lookOf(who).icon, 14), h('span', { class: 'line grow gone' }, word(titleOf(who), 'small soft'), !isGroup(who) && fact(machineIcon(machine), machine)), timeOfLast(lastOf(who)));
}

function conversationRow(who, css) {
  if (HEADS[who]) return h('h2', { key: who, class: 'talks-head small medium soft', css }, HEADS[who]);
  if (typeof who === 'number') return removedLine(who, css);
  if (who.of) return latePart(agentScript, 'subagentLine', who, css);
  if (isRemoved(who)) return removedRow(who, css);
  const last = lastOf(who);
  const news = last && !(talk.selected === who && isSplit() && !talk.away) ? unreadOf(who, sorted.byName.get(who)).length : 0;
  const found = !isGroup(who) && agentAt(who);
  const now = found && stateOf(who, found);
  const look = lookOf(who);
  const title = talkTitle(who);
  const { roles = [], project = null } = (found && workOf(who)) || {};
  const does = [isLead(who) && 'lead', ...roles].filter(Boolean).join(', ');
  const said = conversationPreview(who, last);
  return row({
    key: who, height: heightOfTalk(who) - 8, selected: talk.selected === who, paint: look.paint, tip: who, drop: who, css,
    name: [title, who, look.person && `of ${look.person}`, now && now.word, does, project, news > 0 && `${news} new`, said].filter(Boolean).join(', '),
  }, () => openConversation(who),
  h('span', { class: 'glyph' }, whoIcon(look, 18)),
  h('span', { class: 'lines grow' },
    h('span', { class: 'line' }, h('span', { class: 'cut medium grow who-name' }, title), timeOfLast(last)),
    h('span', { class: 'line where' }, ownerMark(look), whereFacts(who), does && h('span', { class: 'small soft cut role', 'data-tip': does }, does), project && h('span', { class: 'small soft cut project', 'data-tip': `Project ${project}` }, project)),
    h('span', { class: 'line preview' }, now && h('span', { class: `small medium state ${now.tone}`, 'data-tip': tipOf(now) }, icon(now.icon, 14, now.tone), now.word), said && faint(said),
      news > 0 && h('span', { class: 'count news', 'aria-label': `${news} new` }, news > 99 ? '99+' : news))));
}

// A place in one word with its icon. What is cut can be read in the tip.
const fact = (glyph, text, about = text) => h('span', { class: 'at fact', 'data-tip': about }, icon(glyph, 14), h('span', { class: 'cut' }, text));
// Where an agent is: its machine and the room. Of a group, how many are in it.
const whereFacts = (who, isCounted = true) => [
  !isGroup(who) && fact(machineIcon(address(who).machine), address(who).machine, `Machine ${address(who).machine}`),
  isGroup(who) && h('span', { class: 'small soft', 'data-tip': 'Type this in a message or a command' }, who),
  who !== EVERYBODY && state.status && state.status.room && fact('STACK', state.status.room, `Room ${state.status.room}`),
  isGroup(who) && isCounted && h('span', { class: 'small soft' }, plural(inGroup(who).length, 'agent', 'agents')),
];

// What an agent does now. The Human comes first: nothing goes on until they answer.
function stateOf(who, { machine, agent }) {
  if (blocking().some(({ room, what }) => room === here.id && !(what.item && isAnswering(what.item)) && whoWaits(what) === who)) {
    return { icon: 'BELL_RINGING', word: 'Waiting for you', tone: 'warn', about: 'What it asks is in the Inbox' };
  }
  const now = agentLook(machine, agent);
  if (!machine.online) return { ...now, word: 'Offline', about: `${machine.name} cannot be reached. A message waits until it is back` };
  if (agent.status === 'offline') return { ...now, word: agent.since ? `Offline since ${sinceWhen(agent.since)}` : 'Offline', about: 'Its Claude is closed. A message waits until it is opened' };
  // The colour that working has elsewhere says here whose an agent is.
  if (agent.status === 'working') return { ...now, tone: 'good' };
  return agent.status === 'idle' && !stoppedOf(machine, agent) ? { ...now, word: 'Ready' } : now;
}
const tipOf = ({ word: name, about }) => (about ? `${name}. ${about}` : name);

function conversationPreview(who, last) {
  const draft = talk.drafts.get(who);
  if (draft && !isEmptyDraft(draft)) return `Draft: ${oneLine(draft.text, 80) || plural(draft.files.length, 'file', 'files')}`;
  // Its state is there in any case, and says enough.
  if (!last) return isGroup(who) ? aboutGroup(who) : null;
  const author = authorOf(last.item, last.message);
  const { text, attachments, subagent } = last.message;
  const body = (subagent ? 'To a subagent: ' : '') + (oneLine(text, 80) || plural(attachments.length, 'file', 'files'));
  if (!author) return `${otherAuthor(last.item) || ownAuthor(last.item)}: ${body}`;
  return author === who ? body : `${nameIn(author)}: ${body}`;
}

function conversation(who, alone) {
  const title = talkTitle(who);
  const look = lookOf(who);
  return h('div', { key: `with ${who}`, class: 'fills' },
    h('header', { class: 'line head' },
      alone && iconButton('ARROW_LEFT', 'Back', goBack),
      isPhone() ? h('span', { class: `lines grow ${look.paint}` }, h('h1', { class: 'line title' }, whoIcon(look, 20), h('span', { class: 'cut who-name' }, title)), h('span', { class: 'line talk-state' }, conversationAbout(who)), h('span', { class: 'line where' }, ownerMark(look), whereFacts(who, false)))
        : [h('span', { class: `line grow ${look.paint}` }, h('h1', { class: 'line title', 'data-tip': who }, whoIcon(look, 20), h('span', { class: 'cut who-name' }, title)), h('span', { class: 'line where' }, ownerMark(look), whereFacts(who, false))), conversationAbout(who)],
      iconButton('MAGNIFYING_GLASS', 'Search in this chat', () => withScript(chat, ({ openFind }) => openFind()), { tip: 'Search here (F)' }),
      latePart(driveScript, 'tuneButton', who, alone),
      !isGroup(who) && agentAt(who) && button('Its work', () => openAgent(who), { icon: 'WRENCH', bareIcon: alone, 'aria-label': `See the work of ${title}`, tip: 'What it did (V)' }), talkMenu(who)),
    // A phone has room for the messages only. The page of the agent tells the rest.
    !isPhone() && whereIs(who),
    latePart(driveScript, 'gauges', who),
    chat.made && chat.made.findBar(who),
    lateView(chat, 'messageList', who),
    chat.made && chat.made.jumpButton(who),
    composer(who));
}

// What a tooltip in the overview says, for those who have no mouse.
// So is the address of one whose title is not its name.
function whereIs(who) {
  const found = !isGroup(who) && agentAt(who);
  const running = found ? subagentsOf(found.machine, found.agent.name) : [];
  const about = [!isGroup(who) && titleOf(who) !== address(who).agent && who, ...(found ? placeOf(who, found.agent) : []), running.length && `Subagents: ${subagentSummary(running)}`].filter(Boolean);
  return about.length > 0 && h('p', { key: 'about', class: 'faint about' }, about.join(' · '));
}

// Who is on the other side right now.
function conversationAbout(who) {
  if (isGroup(who)) return button(plural(inGroup(who).length, 'agent', 'agents'), () => openPart('agents'), { icon: 'USERS_THREE', tip: aboutGroup(who) });
  const found = agentAt(who);
  if (!found) return isGone(who) ? badge('PROHIBIT', 'Removed', 'plain') : badge('WARNING', 'Not enabled now', 'warn');
  const mark = stateOf(who, found);
  return [badge(mark.icon, mark.word, mark.tone, mark.about)];
}
