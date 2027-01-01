// The questions that Claude asks in its terminal, answered here in the same way: one
// after the other, each with its choices, a note and an answer of one's own.

// Which question of a card is on screen, by card.
const stepOf = new Map();
// After another question came, a second press does not send yet.
let turnedAt = 0;

const picksOf = (key, questions, room) => cardsOf(room).picks.get(key) || questions.map(newPick);
const stepIn = (key, questions) => Math.min(stepOf.get(key) || 0, questions.length - 1);

function changePick(key, questions, room, index, changes) {
  const picks = picksOf(key, questions, room);
  Object.assign(picks[index], changes);
  cardsOf(room).picks.set(key, picks);
  draw();
}

function goToStep(key, step) {
  stepOf.set(key, step);
  turnedAt = Date.now();
  draw();
}

const withoutAnswer = (picks) => picks.flatMap((pick, index) => (isPicked(pick) ? [] : [index]));

function sendPicks(item, questions, room) {
  const key = idOf(item.id);
  const picks = picksOf(key, questions, room);
  if (dialogBusy(key, room) || withoutAnswer(picks).length || Date.now() - turnedAt < SETTLE) return;
  answerDialog(item, {
    picks: picks.map((pick) => ({
      options: [...pick.options].sort((a, b) => a - b), other: pick.own ? pick.other.trim() : '', notes: pick.noted ? pick.notes.trim() : '',
    })),
  }, room);
}

// Goes on from the question on screen: to the next one, to one that was left out, or it
// sends them. Returns whether the one on screen has an answer.
function goOn(item, questions, room) {
  const key = idOf(item.id);
  const picks = picksOf(key, questions, room);
  const step = stepIn(key, questions);
  if (!isPicked(picks[step])) return false;
  const missing = withoutAnswer(picks);
  if (step < questions.length - 1) goToStep(key, step + 1);
  else if (missing.length) goToStep(key, missing[0]);
  else sendPicks(item, questions, room);
  return true;
}

function questionsBody(item, questions, room) {
  const key = idOf(item.id);
  const picks = picksOf(key, questions, room);
  const step = stepIn(key, questions);
  const reason = dialogBusy(key, room);
  const missing = withoutAnswer(picks).map((index) => index + 1);
  const one = questions.length === 1;
  const isLast = step === questions.length - 1;
  const left = one ? 'Choose or write an answer first'
    : `Still without an answer: ${missing.length === 1 ? 'question' : 'questions'} ${missing.join(', ')}`;
  const isReady = isLast || !missing.length;
  return h('div', {
    key: 'questions', class: 'asks', onkeydown: (event) => {
      if (event.key !== 'Enter' || event.isComposing) return;
      // In a text, Enter with Shift makes a new line, and so does Enter on a touch screen.
      const isText = event.target.type === 'textarea' && !event.shiftKey && !isTouch.matches;
      if (!isText && !/^(radio|checkbox)$/.test(event.target.type || '')) return;
      event.preventDefault();
      goOn(item, questions, room);
    },
  },
  !one && h('div', { key: 'steps', class: 'line wraps steps', role: 'group', 'aria-label': 'The questions' }, questions.map(({ header: topic }, index) => h('button', {
    key: `step ${index}`, type: 'button', class: `segment step ${index === step ? 'selected' : ''}`, 'aria-current': index === step ? 'step' : null,
    'aria-label': `Question ${index + 1}: ${oneLine(topic, 60)}${isPicked(picks[index]) ? ', has an answer' : ''}`, onclick: () => goToStep(key, index),
  }, isPicked(picks[index]) ? icon('CHECK', 16, 'good') : h('span', { class: 'faint' }, index + 1), word(oneLine(topic, 40) || `Question ${index + 1}`)))),
  choiceView(`${key} ${step}`, questions[step], picks[step], one ? null : `Question ${step + 1} of ${questions.length}`,
    (changes) => changePick(key, questions, room, step, changes), reason),
  h('div', { key: 'answers', class: 'outcomes' }, h('div', { class: 'outcome' },
    h('div', { class: 'line wraps' },
      !one && step > 0 && button('Back', () => goToStep(key, step - 1), { key: 'back', blocked: reason }),
      !isLast && button('Next question', () => goToStep(key, step + 1), { key: 'forward', look: missing.length ? 'primary' : '', blocked: reason }),
      isReady && button(one ? 'Send answer' : 'Send answers', () => sendPicks(item, questions, room), { key: 'send', icon: 'PAPER_PLANE_RIGHT', look: 'primary', blocked: reason || (missing.length ? left : null) })),
    note(missing.length ? `${left}.` : 'Claude goes on with it at once, and the same question in its terminal closes.'))));
}

// Shows the key of each choice where there is a keyboard.
const hasKeys = () => prefs.letters && !isTouch.matches && !isPhone();

// One question. `about` counts it, if there are several.
function choiceView(id, { text, header: topic, options, several }, pick, about, change, reason) {
  const off = Boolean(reason);
  const kind = several ? 'checkbox' : 'radio';
  const own = (on) => {
    change(ownPick(several, on));
    if (on) wantFocus(`own ${id}`);
  };
  const offer = (key, chosen, choose, label, description, number) => h('label', { key, class: `offer ${chosen ? 'chosen' : ''}` },
    h('input', { type: kind, name: id, checked: chosen, disabled: off, onchange: (event) => choose(event.target.checked) }),
    h('span', { class: 'lines grow' }, h('span', { class: 'medium wrapped' }, label), clean(description).trim() && note(description)),
    hasKeys() && number < 10 && h('kbd', { 'aria-hidden': 'true' }, number));
  const area = (key, hint, value, write) => h('textarea', {
    key, id: `${key} ${id}`, class: 'well written', rows: 2, maxlength: MAX_PICK, placeholder: hint, 'aria-label': `${hint}: ${oneLine(text, 80)}`,
    value, disabled: off, oninput: (event) => write(event.target.value),
  });
  return h('div', { key: `question ${id}`, class: 'ask', role: several ? 'group' : 'radiogroup', 'aria-label': oneLine(text, 300) },
    h('p', { class: 'faint wrapped' }, [about, oneLine(topic, 60), options.length > 0 && (several ? 'choose one or more' : 'choose one')].filter(Boolean).join(' · ')),
    h('p', { class: 'text medium' }, text),
    options.map(({ label, description }, index) =>
      offer(`option ${index}`, pick.options.includes(index), (on) => change(togglePick(several, pick, index, on)), label, description, index + 1)),
    options.length > 0 && offer('own', pick.own, own, 'Another answer', 'In your own words.', options.length + 1),
    (pick.own || !options.length) && area('own', 'Your answer', pick.other,
      (other) => change({ other, own: options.length > 0 || Boolean(other) })),
    pick.noted ? [h('p', { key: 'about note', class: 'faint' }, 'Your note about this question'),
      area('note', 'A note for the agent (optional)', pick.notes, (notes) => change({ notes }))]
      : h('div', { key: 'add', class: 'line' }, button('Add a note', () => {
        change({ noted: true });
        wantFocus(`note ${id}`);
      }, { icon: 'PLUS', look: 'bare', small: true, blocked: reason })));
}

// An answer of one's own takes the place of a single choice, and adds to several.
const ownPick = (several, own) => ({ own, ...(several ? {} : { options: [] }) });
function togglePick(several, pick, index, on) {
  if (!several) return { options: [index], own: false };
  const others = pick.options.filter((other) => other !== index);
  return { options: on ? [...others, index] : others };
}

// The marked card, if it has questions of Claude and a key may act on it now.
function markedQuestions() {
  const entry = markedEntry();
  const item = entry && entry.what.kind === 'dialog' && entry.what.item;
  if (!item || !askOf(item).questions) return null;
  const isQuiet = !isSettling() && isSteady() && Date.now() >= restUntil && isInSight(markedCard());
  return { item, room: entry.room, questions: askOf(item).questions, isQuiet };
}

// A number chooses in the marked card. Returns whether there is one.
function chooseMarked(number) {
  const marked = markedQuestions();
  if (!marked) return false;
  const { item, room, questions, isQuiet } = marked;
  const key = idOf(item.id);
  const step = stepIn(key, questions);
  const { options, several } = questions[step];
  const pick = picksOf(key, questions, room)[step];
  if (!isQuiet || dialogBusy(key, room)) return true;
  if (number <= options.length) changePick(key, questions, room, step, togglePick(several, pick, number - 1, !pick.options.includes(number - 1)));
  else if (number === options.length + 1 && options.length) {
    changePick(key, questions, room, step, ownPick(several, true));
    wantFocus(`own ${key} ${step}`);
  }
  return true;
}

// Enter goes on once the question on screen has an answer. Returns whether it did.
function enterMarked() {
  const marked = markedQuestions();
  return Boolean(marked) && (!marked.isQuiet || goOn(marked.item, marked.questions, marked.room));
}
