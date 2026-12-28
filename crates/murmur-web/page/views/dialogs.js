// What Claude Code itself asks: questions with choices, and whether it may use
// a tool. The first answer counts, whether it is given here, on another screen
// or in the terminal.

// As in murmur-proto, in letters that can take four bytes each.
const MAX_PICK = 4000;
// How long one that ended elsewhere is still shown if nothing was written in it.
const FAREWELL = MINUTE;
// After the cards moved, a finger may land on another one than was meant.
const SETTLE = 600;

// What belongs to the cards of one session.
function newCards() {
  return {
    // By dialog: what was picked and written for each question.
    picks: new Map(),
    // Dialogs that were answered here, and all that were open before.
    answered: new Set(),
    listed: new Map(),
    // Those that ended elsewhere: { key, item, touched, at }.
    ended: [],
    // Where a new orchestrator is to start.
    begin: {},
  };
}

let cardsMoved = 0;
const isSteady = () => Date.now() - cardsMoved > SETTLE;

const isElsewhere = (session) => Boolean(session) && session !== here.id;

// Drafts stay with their session, also when it is answered from another one.
function cardsOf(session) {
  if (!isElsewhere(session)) return talk;
  if (!here.elsewhere.has(session)) here.elsewhere.set(session, newTalk());
  return here.elsewhere.get(session);
}

const sessionNamed = (session) => (sessions().find(({ id }) => id === session) || { name: 'another session' }).name;
const elsewhereBadge = (session) => isElsewhere(session) && badge('STACK', sessionNamed(session), 'plain', 'The session it belongs to');

const openDialogs = () => (state.status && state.status.dialogs) || [];
const askOf = (item) => item.event.dialog.ask;
const dialogFrom = (item) => currentAddress(hex(item.id.author), { agent: item.event.dialog.from, machine: item.machine });
// An agent with the same address in the shown session is another one.
const dialogTitle = (item, session) => (isElsewhere(session) ? item.event.dialog.from : titleOf(dialogFrom(item)));

// The title of a card. It wraps, because the decision depends on it.
const cardTitle = (glyph, tone, title, about, ...more) => h('div', { key: 'title', class: 'line top' }, icon(glyph, 20, tone),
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

function answerDialog(item, reply, session) {
  if (!isSteady()) return;
  act({ kind: 'dialog', path: 'dialog', session, key: idOf(item.id), item, reply, agent: dialogTitle(item, session), body: { dialog: item.id, reply } });
}

function dialogAnswered({ key, session }) {
  const cards = cardsOf(session);
  cards.answered.add(key);
  cards.picks.delete(key);
}

// Why it cannot be answered now, if that is so.
function dialogBusy(key, session) {
  if (cardsOf(session).answered.has(key)) return 'Your answer is on its way';
  return blocked() || (isPending((action) => action.kind === 'dialog' && action.key === key) ? 'It is being sent' : null);
}

function dialogCard(item, session) {
  const key = idOf(item.id);
  const ask = askOf(item);
  const time = item.timestamp.millis;
  const title = `${dialogTitle(item, session)} ${dialogAsks(ask)}`;
  return card({ key, class: 'ask-card', 'aria-label': title },
    cardTitle(ask.permission ? 'SHIELD_CHECK' : 'BELL_RINGING', 'warn', title, `${dialogFrom(item)} · ${when(time)}`, elsewhereBadge(session)),
    ask.permission ? permissionBody(item, ask.permission, session) : questionsBody(item, ask.questions, session));
}

function permissionBody(item, { tool, detail, is_cut: isCut }, session) {
  const [, what] = toolText(tool);
  const reason = dialogBusy(idOf(item.id), session);
  const shown = clean(detail);
  const lines = shown.split('\n').length;
  const answer = (allow) => () => answerDialog(item, { allow }, session);
  const warning = (key, text) => h('div', { key, class: 'line top caution' }, icon('WARNING', 16, 'warn'), h('p', { class: 'wrapped' }, text));
  return [
    h('p', { key: 'what', class: 'small soft' }, `${isCut ? 'Only the start of the' : 'The whole'} ${what}${lines > 12 ? `, ${lines} lines` : ''}:`),
    h('div', { key: 'detail', class: 'well command' }, h('pre', null, shown.trim() ? shown : '(nothing to show)')),
    shown !== detail.replace(/\r\n/g, '\n') && warning('hidden', `This ${what} has invisible characters, which are left out here. That can be a trick. If you do not know why, deny it.`),
    isCut && warning('cut', `You do not see everything: the ${what} is too long to show here. Allow it only if you know the rest. To be safe, deny it and ask the agent for smaller steps.`),
    h('div', { key: 'answers', class: 'outcomes' },
      outcome(button(isCut ? 'Allow anyway' : 'Allow once', answer(true), { icon: 'CHECK', look: isCut ? '' : 'primary', blocked: reason }),
        `It happens now on ${item.machine}, this one time. For the next one you are asked again.${isLocked() ? ' Needs your PIN.' : ''}`),
      outcome(button('Deny', answer(false), { icon: 'X', look: 'danger', blocked: reason }),
        'It does not happen. The agent is told so and carries on without it.')),
    h('p', { key: 'end', class: 'faint' }, 'Without an answer it is denied 10 minutes after it was asked.'),
  ];
}

const newPick = () => ({ options: [], own: false, other: '', noted: false, notes: '' });
const isPicked = (pick) => (pick.own ? Boolean(pick.other.trim()) : pick.options.length > 0);
const isTouched = (picks) => Boolean(picks) && picks.some((pick) => pick.options.length || pick.other.trim() || pick.notes.trim());

function questionsBody(item, questions, session) {
  const key = idOf(item.id);
  const { picks: kept } = cardsOf(session);
  const picks = kept.get(key) || questions.map(newPick);
  const change = (index, changes) => {
    Object.assign(picks[index], changes);
    kept.set(key, picks);
    draw();
  };
  const reason = dialogBusy(key, session);
  const missing = picks.flatMap((pick, index) => (isPicked(pick) ? [] : [index + 1]));
  const one = questions.length === 1;
  const left = one ? 'Choose or write an answer first'
    : `Still without an answer: ${missing.length === 1 ? 'question' : 'questions'} ${missing.join(', ')}`;
  const send = () => answerDialog(item, {
    picks: picks.map((pick) => ({
      options: [...pick.options].sort((a, b) => a - b), other: pick.own ? pick.other.trim() : '', notes: pick.noted ? pick.notes.trim() : '',
    })),
  }, session);
  return [
    questions.map((choice, index) => choiceView(`${key} ${index}`, choice, picks[index],
      one ? null : `Question ${index + 1} of ${questions.length}`, (changes) => change(index, changes), reason)),
    h('div', { key: 'answers', class: 'outcomes' }, outcome(
      button(one ? 'Send answer' : 'Send answers', send, { icon: 'PAPER_PLANE_RIGHT', look: 'primary', blocked: reason || (missing.length ? left : null) }),
      missing.length ? `${left}.` : 'The agent goes on with it at once, and the same question in its terminal closes.')),
  ];
}

// One question. `about` counts it, if there are several.
function choiceView(id, { text, header: topic, options, several }, pick, about, change, reason) {
  const off = Boolean(reason);
  const kind = several ? 'checkbox' : 'radio';
  const toggle = (index, on) => {
    if (!several) return change({ options: [index], own: false });
    const others = pick.options.filter((other) => other !== index);
    return change({ options: on ? [...others, index] : others });
  };
  const own = (on) => {
    change({ own: on, ...(several ? {} : { options: [] }) });
    if (on) wantFocus(`own ${id}`);
  };
  const offer = (key, chosen, choose, label, description) => h('label', { key, class: `offer ${chosen ? 'chosen' : ''}` },
    h('input', { type: kind, name: id, checked: chosen, disabled: off, onchange: (event) => choose(event.target.checked) }),
    h('span', { class: 'lines grow' }, h('span', { class: 'medium wrapped' }, label), clean(description).trim() && note(description)));
  const area = (key, hint, value, write) => h('textarea', {
    key, id: `${key} ${id}`, class: 'well written', rows: 2, maxlength: MAX_PICK, placeholder: hint, 'aria-label': `${hint}: ${oneLine(text, 80)}`,
    value, disabled: off, oninput: (event) => write(event.target.value),
  });
  return h('div', { key: `question ${id}`, class: 'ask', role: several ? 'group' : 'radiogroup', 'aria-label': oneLine(text, 300) },
    h('p', { class: 'faint wrapped' }, [about, oneLine(topic, 60), options.length > 0 && (several ? 'choose one or more' : 'choose one')].filter(Boolean).join(' · ')),
    h('p', { class: 'text medium' }, text),
    options.map(({ label, description }, index) =>
      offer(`option ${index}`, pick.options.includes(index), (on) => toggle(index, on), label, description)),
    options.length > 0 && offer('own', pick.own, own, 'Another answer', 'In your own words.'),
    (pick.own || !options.length) && area('own', 'Your answer', pick.other,
      (other) => change({ other, own: options.length > 0 || Boolean(other) })),
    pick.noted ? [h('p', { key: 'about note', class: 'faint' }, 'Your note about this question'),
      area('note', 'A note for the agent (optional)', pick.notes, (notes) => change({ notes }))]
      : h('div', { key: 'add', class: 'line' }, button('Add a note', () => {
        change({ noted: true });
        wantFocus(`note ${id}`);
      }, { icon: 'PENCIL_SIMPLE', look: 'bare', small: true, blocked: reason })));
}

// Compares what is open with what was open before. What ended elsewhere while
// the Human was at it does not just vanish.
function settleDialogs(status) {
  const open = new Map((status.dialogs || []).map((item) => [idOf(item.id), item]));
  const isWatched = ['Home', 'Approvals'].includes(state.view);
  for (const [key, item] of talk.listed) {
    if (open.has(key)) continue;
    cardsMoved = Date.now();
    const touched = isTouched(talk.picks.get(key));
    const isOwn = talk.answered.has(key) || isPending((action) => action.kind === 'dialog' && action.key === key);
    if (isOwn || !(touched || isWatched)) continue;
    talk.ended = [...talk.ended, { key, item, touched, at: Date.now() }].slice(-5);
    say(`${dialogTitle(item)}: this was settled elsewhere`);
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
  expired: 'Nobody answered within 10 minutes, so it was denied.',
};

function endedCard({ key, item, touched }) {
  const how = endOf(key);
  const text = (typeof how === 'string' && ENDS[how]) || (how ? 'It was answered on another screen.' : 'It was answered elsewhere, or is not needed any more.');
  const leave = () => {
    talk.ended = talk.ended.filter((other) => other.key !== key);
    draw();
  };
  return card({ key, class: 'ask-card' },
    cardTitle('CHECK_CIRCLE', 'plain', `Settled: ${dialogTitle(item)} ${dialogAsks(askOf(item))}`, `${dialogFrom(item)} · ${when(item.timestamp.millis)}`),
    note(`${text}${touched ? ' What you chose here was not sent.' : ''}`),
    line(button('OK', leave)));
}

// All of them, for the view that lists what waits.
function dialogCards() {
  const ended = talk.ended.filter(({ touched, at: since }) => touched || Date.now() - since < FAREWELL);
  return [...openDialogs().map((item) => dialogCard(item)), ...ended.map(endedCard)];
}
