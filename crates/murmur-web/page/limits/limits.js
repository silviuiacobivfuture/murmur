// How much agents may do without the Human: what is set for an agent, the room and all
// rooms, and who waits at a limit. The words are those of `LimitKind` in murmur-proto.

const LIMIT_KINDS = [
  ['at_once', 'Agents that work at once', 'A message for one more agent waits until another one ends its turn. What you write always arrives.', 100],
  ['minutes', 'Minutes without a word from you', 'Only the time in which the agent works counts. A message from you starts it again.', 10080],
  ['starts', 'Subagents without a word from you', 'How many subagents one agent may start. A message from you starts the count again.', 1000],
  ['five_hour', 'Claude usage in 5 hours, in percent', 'The agent stops when so much of your plan is used. Claude Code reports the number.', 100],
  ['week', 'Claude usage in a week, in percent', 'The same for the limit of a week.', 100],
];
const LIMIT_NOTE = 'At a limit nothing is ended. The agent stops after its turn, and its messages wait. What you write always arrives. Only you can set limits, never an agent.';
const amountOf = (kind, count) => ({
  at_once: `${plural(count, 'agent', 'agents')} at work`, minutes: `${plural(count, 'minute', 'minutes')} of work`, starts: plural(count, 'subagent', 'subagents'),
  five_hour: `${count} percent of the usage in 5 hours`, week: `${count} percent of the usage in a week`,
}[kind]);

const sameOf = (one, other) => (typeof one === 'string' || typeof other === 'string' ? one === other : one.machine || other.machine ? one.machine === other.machine : at(one.agent) === at(other.agent));
const limitsAt = (of) => ((roomNow().limits || []).find((row_) => sameOf(row_.of, of)) || { limits: {} }).limits;
const placeWords = (of) => (of === 'room' ? 'each agent of this room' : of === 'all' ? 'each agent of all rooms' : of.machine || at(of.agent));
const limitLines = (limits) => LIMIT_KINDS.filter(([kind]) => limits[kind] !== undefined && limits[kind] !== null).map(([kind, title]) => `${title}: ${limits[kind] || 'no limit'}`);

// The place whose limit stopped the agent: the nearest one that says something.
const placeOfLimit = (who, kind) => [{ agent: address(who) }, 'room', 'all'].find((of) => limitsAt(of)[kind] !== undefined) || 'room';

const sendLimit = (body, texts, more = {}) => act({ kind: 'limit-set', path: 'asks/limits', body, ...texts, ...more });

// The same sentences as `AtLimit`.
function reachedWords(name, { limit, most, used, works }) {
  if (limit === 'at_once') return `${name} waits for a free place. ${used} work now, and the limit is ${most}.`;
  return `${name} ${works ? 'stops after this turn' : 'stopped'}. It reached its limit of ${amountOf(limit, most)}.`;
}
const nextWords = ({ limit }) => ({
  at_once: 'It goes on by itself when another agent ends its turn. Or let it go on now.',
  minutes: 'Nothing was ended. Messages for it wait. Write to it, let it go on once, or change the limit.',
  five_hour: 'Nothing was ended. It goes on by itself when Claude begins a new window. Or let it go on now.',
}[{ starts: 'minutes', week: 'five_hour' }[limit] || limit]);
const onceWords = ({ limit }) => ({
  at_once: 'It works for one turn, also if that is one agent too many.', minutes: 'The count begins again from zero.',
  five_hour: 'This limit does not count for it until the window ends.',
}[{ starts: 'minutes', week: 'five_hour' }[limit] || limit]);

const goOn = (who, reached, room) => sendLimit({ ask: 'go_on', agent: address(who), limit: reached.limit },
  { done: `${nameIn(who, room)} goes on`, failed: `${nameIn(who, room)} still waits` }, room && { room });

// In the Inbox and on the page of the agent.
function limitCard({ agent, reached, leads }, room = here.id) {
  const who = at(agent);
  const name = nameIn(who, room);
  const title = reachedWords(name, reached);
  const isSending = isPending(({ kind, body }) => kind === 'limit-set' && body.ask === 'go_on' && at(body.agent) === who);
  return h('section', { key: `limit ${who}`, class: 'block', 'aria-label': title },
    cardTitle('HAND_PALM', 'warn', title, `${who} · since ${exact(reached.since)}`),
    h('p', { class: 'text' }, nextWords(reached)),
    leads && note('It is the lead, so the other agents may wait for it too.'),
    reached.waits > 0 && note(`${plural(reached.waits, 'message waits', 'messages wait')} for it.`),
    reached.until && note(`Claude begins a new window ${exact(reached.until)}.`),
    h('div', { class: 'line wraps' },
      button('Go on once', () => goOn(who, reached, room), { icon: 'CHECK', look: 'primary', tip: onceWords(reached), blocked: blocked() || (isSending && 'It is being sent') }),
      button('Change the limit', () => inThisRoom(room, () => openLimits(placeOfLimit(who, reached.limit))), { icon: 'PENCIL_SIMPLE', blocked: blocked() })),
    note(`Go on once: ${onceWords(reached)}`));
}

// What is set for one place belongs to the room that is shown.
function inThisRoom(room, then) {
  if (room && room !== here.id && rooms().length) {
    switchRoom(room);
    addDone('This is in another room. Open it again here');
  } else then();
}

const openLimits = (of) => {
  const now = limitsAt(of);
  const typed = Object.fromEntries(LIMIT_KINDS.map(([kind]) => [kind, now[kind] === undefined || now[kind] === null ? '' : now[kind] === 0 ? 'off' : String(now[kind])]));
  openWithPin({ kind: 'limits', isSheet: true, of, typed, view: limitsView });
  wantFocus('limit-minutes');
};

// Empty: not set here. "off": no limit, whatever is set further away.
function readLimit(text, most) {
  const typed = text.trim().toLowerCase();
  if (!typed) return { value: undefined };
  if (typed === 'off') return { value: 0 };
  return /^\d{1,5}$/.test(typed) && Number(typed) >= 1 && Number(typed) <= most ? { value: Number(typed) } : { wrong: { what: `Write a number from 1 to ${most}, or off`, why: 'Empty means that it is not set here.' } };
}

function limitsView(sheet) {
  const { of, typed } = sheet;
  const kinds = LIMIT_KINDS.filter(([kind]) => kind !== 'at_once' || typeof of === 'string');
  const read = Object.fromEntries(kinds.map(([kind, , , most]) => [kind, readLimit(typed[kind], most)]));
  const limits = Object.fromEntries(Object.entries(read).filter(([, { value }]) => value !== undefined).map(([kind, { value }]) => [kind, value]));
  const isSame = JSON.stringify(limitLines(limits)) === JSON.stringify(limitLines(limitsAt(of)));
  const reason = blocked() || (Object.values(read).some(({ wrong }) => wrong) && 'One of the numbers cannot be used') || (isSame && 'Nothing is different');
  sheet.submit = () => {
    if (reason) return;
    state.overlay = null;
    sendLimit({ ask: 'set', of, limits }, { done: limitLines(limits).length ? `Limits for ${placeWords(of)} are set` : `Nothing is limited for ${placeWords(of)}`, failed: 'The limits are unchanged' });
  };
  return [
    overlayTitle(`Limits for ${placeWords(of)}`), note(LIMIT_NOTE),
    kinds.map(([kind, title, about]) => h('div', { key: kind, class: 'lines' },
      checkedField(`limit-${kind}`, title, typed[kind], (value) => { typed[kind] = value; }, { hint: 'Not set here', help: about, wrong: read[kind].wrong, maxlength: 5, inputmode: 'text' }))),
    note(of === 'all' ? 'It counts in every room, unless the room or the agent has its own.' : of === 'room' ? 'It counts unless an agent has its own. Write off for no limit here.' : 'It counts before what the room says. Write off for no limit.'),
    overlayButtons(button('Save', sheet.submit, { id: 'limits-save', look: 'primary', blocked: reason })),
  ];
}

const limitRow = (of, title) => {
  const lines = limitLines(limitsAt(of));
  return setting(title, lines.length ? lines.join('. ') : 'Nothing is limited.', button('Change', () => openLimits(of), { 'aria-label': `Change the limits for ${placeWords(of)}`, blocked: blocked() || guest() }));
};

// On the page of the room.
function limitsPart() {
  const own = (roomNow().limits || []).filter(({ of }) => typeof of !== 'string');
  const waiting = machines().flatMap((machine) => reachedOn(machine));
  return [
    note(LIMIT_NOTE),
    waiting.map((notice) => limitCard(notice)),
    block({ key: 'limits' }, limitRow('room', 'This room'), limitRow('all', 'All rooms'), own.map(({ of }) => limitRow(of, at(of.agent)))),
    note('For one agent, open its page. Its own limit counts before that of the room, and that of the room before that of all rooms.'),
  ];
}
const limitFacts = (machine) => Object.entries((machine.facts || {}).limits || {});
const reachedOn = (machine) => limitFacts(machine).filter(([, { reached }]) => reached).map(([agent, { reached }]) => ({ agent: { agent, machine: machine.name }, reached }));
function limitWords() {
  const count = (roomNow().limits || []).length;
  const waiting = machines().flatMap(reachedOn).length;
  return [waiting > 0 && `${plural(waiting, 'agent waits', 'agents wait')} at a limit`, count ? 'Some limits are set' : 'No limit'].filter(Boolean).join(' · ');
}

// On the page of an agent: what is set, and how much it did.
function agentLimits(who) {
  const { machine, agent } = agentAt(who);
  if (machine.is_foreign) return null;
  const [, facts] = limitFacts(machine).find(([name]) => name === agent.name) || [null, null];
  const counts = facts && LIMIT_KINDS.map(([kind]) => [kind, { at_once: null, ...facts.used }[kind]]).filter(([, used]) => used !== null && used !== undefined).map(([kind, used]) => amountOf(kind, used)).join(', ');
  return section('Limits', 'Limits', null, facts && facts.reached && limitCard({ agent: address(who), reached: facts.reached, leads: isLead(who) }),
    block({ key: 'limits' }, limitRow({ agent: address(who) }, 'Its own limits'), counts && setting('Since your last word', counts)));
}

Object.assign(CARD_TEXTS, { 'limit-set': [({ failed }) => failed, ({ done }) => done] });
