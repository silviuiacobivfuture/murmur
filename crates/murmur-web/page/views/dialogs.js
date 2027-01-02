// What Claude Code itself asks: questions with choices, and whether it may use
// a tool. The first answer counts, whether it is given here, on another screen
// or in the terminal.

// As in murmur-proto, in letters that can take four bytes each.
const MAX_PICK = 4000;
// How long one that ended elsewhere is still shown if nothing was written in it.
const FAREWELL = MINUTE;
// After the cards moved, a finger may land on another one than was meant.
const SETTLE = 600;

// What belongs to the cards of one room.
function newCards() {
  return {
    // By dialog: what was picked and written for each question.
    picks: new Map(),
    // Dialogs that were answered here, and all that were open before.
    answered: new Set(),
    listed: new Map(),
    // Those that ended elsewhere: { key, item, touched, at }.
    ended: [],
    // Where a new lead is to start.
    begin: {},
  };
}

let cardsMoved = 0;
const isSteady = () => Date.now() - cardsMoved > SETTLE;

const isElsewhere = (room) => Boolean(room) && room !== here.id;

// Drafts stay with their room, also when it is answered from another one.
function cardsOf(room) {
  if (!isElsewhere(room)) return talk;
  if (!here.elsewhere.has(room)) here.elsewhere.set(room, newTalk());
  return here.elsewhere.get(room);
}

// Whether another room has a PIN is only known once it asks for it.
const needsPin = (room) => (!isElsewhere(room) && isLocked() ? ' Needs your PIN.' : '');

const openDialogs = () => (state.status && state.status.dialogs) || [];
const askOf = (item) => item.event.dialog.ask;
const dialogFrom = (item) => currentAddress(hex(item.id.author), { agent: item.event.dialog.from, machine: item.machine });

// The title of a card. It wraps, because the decision depends on it.
const cardTitle = (glyph, tone, title, about, ...more) => h('div', { key: 'title', class: 'line top' }, picture(glyph, tone),
  h('div', { class: 'lines grow' }, h('h2', { class: 'strong wrapped' }, title), h('p', { class: 'faint wrapped' }, about)), ...more);

// A button and what follows from it.
const outcome = (action, text) => h('div', { class: 'outcome' }, action, note(text));

const TOOLS = {
  Bash: ['wants to run a command', 'command'],
  Write: ['wants to write a file', 'file'],
  Edit: ['wants to change a file', 'change'],
  WebFetch: ['wants to open a web page', 'request'],
  WebSearch: ['wants to search the web', 'request'],
};
const toolText = (tool) => (Object.hasOwn(TOOLS, tool) ? TOOLS[tool] : [`wants to use ${oneLine(tool, 80)}`, 'request']);

function dialogAsks({ questions, permission }) {
  if (permission) return toolText(permission.tool)[0];
  return questions.length === 1 ? 'asks you a question' : `asks you ${questions.length} questions`;
}

function answerDialog(item, reply, room) {
  if (!isSteady()) return;
  if (shares.known.has(room)) {
    shareScript.made.answerShared(item, reply, room);
    return;
  }
  act({ kind: 'dialog', path: 'dialog', room, key: idOf(item.id), item, reply, agent: nameIn(dialogFrom(item), room), body: { dialog: item.id, reply } });
}

function dialogAnswered({ key, room }) {
  const cards = cardsOf(room);
  cards.answered.add(key);
  cards.picks.delete(key);
}

// Why it cannot be answered now, if that is so.
function dialogBusy(key, room) {
  if (cardsOf(room).answered.has(key)) return 'Your answer is on its way';
  return blocked() || (isPending((action) => action.kind === 'dialog' && action.key === key) ? 'It is being sent' : null);
}

function dialogCard(item, room) {
  const key = idOf(item.id);
  const ask = askOf(item);
  const time = item.timestamp.millis;
  const title = `${nameIn(dialogFrom(item), room)} ${dialogAsks(ask)}`;
  if (ask.questions) {
    return block({ key, class: 'ask-card of-claude', 'aria-label': title }, cardTitle(...SIGNS.claude, title, `${dialogFrom(item)} · stands still for ${span(time)}`),
      latePart(inboxScript, 'questionsBody', item, ask.questions, room));
  }
  return block({ key, class: 'ask-card', 'aria-label': title }, cardTitle(...SIGNS[signOfAsk(ask)], title, `${dialogFrom(item)} · ${when(time)}`), permissionBody(item, ask.permission, room));
}

function permissionBody(item, { tool, detail, is_cut: isCut }, room) {
  const [, what] = toolText(tool);
  const reason = dialogBusy(idOf(item.id), room);
  const shown = clean(detail);
  const lines = shown.split('\n').length;
  const left = Math.ceil((item.timestamp.millis + 10 * MINUTE - now()) / MINUTE);
  const answer = (allow) => () => answerDialog(item, { allow }, room);
  const warning = (key, text) => h('div', { key, class: 'line top caution' }, icon('WARNING', 16, 'warn'), h('p', { class: 'wrapped' }, text));
  return [
    h('p', { key: 'what', class: 'small soft' }, `${isCut ? 'Only a part of the' : 'The whole'} ${what}${lines > 12 ? `, ${lines} lines` : ''}:`),
    h('div', { key: 'detail', class: 'well command' }, h('pre', null, shown.trim() ? shown : '(nothing to show)')),
    shown !== detail.replace(/\r\n/g, '\n') && warning('hidden', `This ${what} has invisible characters, which are left out here. That can be a trick. If you do not know why, deny it.`),
    isCut && warning('cut', `You do not see everything: the ${what} is too long to show here. Allow it only if you know the rest. To be safe, deny it. Then ask the agent for smaller steps.`),
    h('div', { key: 'answers', class: 'outcomes' },
      outcome(button(isCut ? 'Allow anyway' : 'Allow once', answer(true), { icon: 'CHECK', look: isCut ? '' : 'primary', blocked: reason, 'data-answer': 'yes' }),
        `It happens now on ${item.machine}, this one time. murmur asks you again for the next one.${needsPin(room)}`),
      outcome(button('Deny', answer(false), { icon: 'X', look: 'danger', blocked: reason, 'data-answer': 'no' }),
        'It does not happen. murmur tells the agent, and it goes on without it.')),
    h('p', { key: 'end', class: 'faint' }, `If nobody answers within 10 minutes, murmur denies it. ${left > 0 ? `About ${left} min are left.` : 'It is about to end.'}`),
  ];
}

const newPick = () => ({ options: [], own: false, other: '', noted: false, notes: '' });
const isPicked = (pick) => (pick.own ? Boolean(pick.other.trim()) : pick.options.length > 0);
const isTouched = (picks) => Boolean(picks) && picks.some((pick) => pick.options.length || pick.other.trim() || pick.notes.trim());

// Compares what is open with what was open before. What ended elsewhere while
// the Human was at it does not just vanish.
function settleDialogs(status) {
  const open = new Map((status.dialogs || []).map((item) => [idOf(item.id), item]));
  const isWatched = state.view === 'Home';
  for (const [key, item] of talk.listed) {
    if (open.has(key)) continue;
    cardsMoved = Date.now();
    const touched = isTouched(talk.picks.get(key));
    const isOwn = talk.answered.has(key) || isPending((action) => action.kind === 'dialog' && action.key === key);
    if (isOwn || !(touched || isWatched)) continue;
    talk.ended = [...talk.ended, { key, item, touched, at: Date.now() }].slice(-5);
    say(`${nameIn(dialogFrom(item))}: this was settled elsewhere`);
  }
  talk.listed = open;
  for (const cards of [talk.picks, talk.answered]) for (const key of cards.keys()) if (!open.has(key)) cards.delete(key);
}

// How it ended, from the history.
function endOf(key) {
  const end = log.sorted.findLast(({ event }) => event.dialog_closed && idOf(event.dialog_closed.dialog) === key);
  return end ? end.event.dialog_closed.how : null;
}

const ENDS = {
  terminal: 'It was answered in the terminal.',
  cancelled: 'It needs no answer any more: the agent was stopped, or it went on without one.',
  expired: 'Nobody answered within 10 minutes, so murmur denied it.',
};

function endedCard({ key, item, touched }) {
  const how = endOf(key);
  const text = (typeof how === 'string' && ENDS[how]) || (how ? 'It was answered on another screen.' : 'It was answered elsewhere, or is not needed any more.');
  const leave = () => {
    talk.ended = talk.ended.filter((other) => other.key !== key);
    draw();
  };
  return block({ key, class: 'ask-card' },
    cardTitle('CHECK_CIRCLE', 'plain', `Settled: ${nameIn(dialogFrom(item))} ${dialogAsks(askOf(item))}`, `${dialogFrom(item)} · ${when(item.timestamp.millis)}`),
    note(`${text}${touched ? ' What you chose here was not sent.' : ''}`),
    line(button('OK', leave)));
}

// What ended elsewhere while something was chosen here, which was not sent. The others are
// in the list of what was answered.
const endedCards = () => talk.ended.filter(({ touched }) => touched).map(endedCard);
