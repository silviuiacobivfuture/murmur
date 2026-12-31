// Proposals: those of agents and of other people for a text of this Human, and those
// of this Human for the agent of somebody else. Nothing counts before the yes.

const sameText = (one, other) => keyOfText(one) === keyOfText(other);
const proposalsOf = (of) => texts.proposals.filter((one) => one.is_yours && !one.answer && sameText(one.of, of));
const myProposal = (of) => texts.proposals.find((one) => !one.is_yours && sameText(one.of, of));
// Who asks, by the name that murmur knows.
function proposerOf({ by, machine, human }) {
  const who = by && by.agent ? `${by.agent}@${machine}` : by === 'human' && !human ? 'You' : `somebody on ${machine}`;
  return human ? `${oneLine(human, 64)} (${who})` : who;
}

// Opens the text that a proposal is about, with it.
const openProposal = ({ of, is_yours: isYours }) => openContext(of, isYours ? 'proposals' : 'text');

const proposalsPart = (doc) => h('div', { key: 'part', id: 'scroll-text', class: 'scroll text-part' }, proposalsOf(doc.of).map((one) => proposalView(doc, one)));

function proposalView(doc, one) {
  const { id, at: time, why, way, now: before, result, human } = one;
  const key = `${id.author}-${id.sequence}`;
  const who = proposerOf(one);
  doc.answers ||= new Map();
  if (!doc.answers.has(key)) doc.answers.set(key, { text: null, note: '' });
  const answer = doc.answers.get(key);
  const whole = answer.text === null ? result : answer.text;
  const isLong = lettersOf(whole) > mostOf(doc);
  const send = (body, more) => changeText(doc, { id, note: answer.note.trim(), ...body }, {
    who, ...more, after: () => {
      doc.answers.delete(key);
      doc.tab = 'text';
      readText(doc);
    },
  });
  const accept = () => send({ ask: 'accept', over: one.over, text: answer.text !== null && answer.text !== result ? answer.text : null }, { kind: 'context-yes' });
  return h('section', { key, class: 'lines proposal', 'aria-label': `Proposal of ${who}` },
    h('p', { class: 'line medium' }, icon('HAND_PALM', 18, 'warn'), h('span', null, `${who} proposes ${way === 'add' ? 'something more' : 'another text'}`)),
    h('p', { class: 'small soft' }, when(time)),
    why ? h('div', { class: 'lines' }, h('span', { class: 'small soft' }, 'Why, in their words'), h('p', { class: 'text' }, clean(why))) : note('They gave no reason.'),
    h('p', { class: 'line small warn' }, icon('WARNING', 16, 'own'), h('span', null, human ? 'Another person wrote this. Say yes only if you want it yourself.' : 'An agent wrote this. Say yes only if you want it yourself.')),
    answer.text === null ? diffView(before || '', whole, 'What would change')
      : h('label', { class: 'checked' }, h('span', { class: 'medium' }, 'The whole text after your yes'), h('span', { class: 'well field long-field' }, h('textarea', { id: `text-changed-${key}`, rows: 8, value: answer.text, oninput: (event) => {
        answer.text = event.target.value;
        draw();
      } })), isLong && h('span', { class: 'small bad' }, `At most ${mostOf(doc)} characters`)),
    checkedField(`text-note-${key}`, 'Your answer to them', answer.note, (value) => { answer.note = value; }, { help: 'You can leave it empty.', maxlength: MOST_NOTE }),
    h('div', { class: 'line wraps ends' }, button('Say no', () => send({ ask: 'refuse' }, { kind: 'context-no' }), { blocked: blocked() }),
      button(answer.text === null ? 'Change it first' : 'Show what changes', () => {
        // What was typed stays.
        if (answer.text === null) answer.text = answer.kept ?? result;
        else Object.assign(answer, { kept: answer.text, text: null });
        draw();
      }), button('Accept it', accept, { id: `text-yes-${key}`, look: isNarrow() ? 'primary' : '', icon: 'CHECK', blocked: blocked() || (isLong && 'The text is too long') })));
}

// The agent of another Human: what they show, and a proposal to them.
function proposeView(doc) {
  const { of, info } = doc;
  const { machine } = agentAt(at(of.agent));
  const owner = otherOf(machine);
  const text = nowOf(doc).text;
  const mine = myProposal(of);
  return column('propose', WIDEST,
    section('theirs', 'Their text', null, block(null, info.shared
      ? h('p', { class: text ? 'text' : 'faint' }, clean(text) || 'There is no text for this agent.')
      : note(`${owner} does not show the text of this agent. You can still propose something.`))),
    section('mine', 'Your proposal', null, block(null, mine ? myPart(doc, mine, owner) : wishPart(doc, owner, text))));
}

function wishPart(doc, owner, text) {
  const { wish } = doc;
  const { way } = wish;
  const isAll = way === 'replace';
  const [body, why] = [wish.text.trim(), wish.why.trim()];
  const count = lettersOf(isAll || !text ? body : `${text}\n\n${body}`);
  const reason = blocked() || (!body && 'Write first what you propose') || (!why && 'Say why you want it') || (count > MOST_LETTERS && `At most ${MOST_LETTERS} characters together`) || (lettersOf(why) > MOST_NOTE && `The reason has at most ${MOST_NOTE} characters`);
  const change = (name) => (event) => {
    wish[name] = event.target.value;
    draw();
  };
  const choose = (next) => {
    // The present text is a good beginning for another one.
    if (next === 'replace' && !body) wish.text = text;
    if (next === 'add' && body === text) wish.text = '';
    wish.way = next;
    draw();
  };
  const send = () => changeText(doc, { ask: 'propose', from: 'user', of: doc.of, way, text: body, why }, {
    kind: 'context-wish', who: owner, after: () => {
      Object.assign(wish, { text: '', why: '' });
      readText(doc);
    },
  });
  return [
    note(`Only ${owner} decides about this agent. They see who asks, your reason, and what would change.`),
    segmented('text-way', [['add', null, 'Add something'], ['replace', null, 'Another text']], way, choose),
    h('label', { key: 'text', class: 'checked' }, h('span', { class: 'medium' }, isAll ? 'The whole new text' : 'What to add at the end'), h('span', { class: 'well field long-field' }, h('textarea', { id: 'text-propose', rows: isAll ? 8 : 4, value: wish.text, oninput: change('text') }))),
    h('label', { key: 'why', class: 'checked' }, h('span', { class: 'medium' }, 'Why?'), h('span', { class: 'well field long-field' }, h('textarea', { id: 'text-why', rows: 2, value: wish.why, placeholder: 'For example: we agreed on this today', oninput: change('why') }))),
    isAll && text && body !== text && body && diffView(text, body, 'What would change'),
    h('div', { key: 'send', class: 'line ends' }, button(`Send it to ${owner}`, send, { id: 'text-send', look: 'primary', blocked: reason }))];
}

const ENDS = {
  accepted: ['CHECK_CIRCLE', 'good', 'accepted it'], changed: ['CHECK_CIRCLE', 'good', 'accepted it with changes'], refused: ['X_CIRCLE', 'plain', 'said no'],
};

function myPart(doc, one, owner) {
  const { id, answer, text, why, at: time } = one;
  const end = answer && ENDS[answer.how];
  const away = () => changeText(doc, { ask: answer ? 'seen' : 'withdraw', id }, { kind: 'context-away' });
  return [
    h('p', { key: 'how', class: 'line medium' }, icon(end ? end[0] : 'HOURGLASS', 18, end ? end[1] : 'plain'), h('span', null, end ? `${owner} ${end[2]}` : `Waits for ${owner}`)),
    answer && answer.note && h('p', { key: 'note', class: 'text' }, clean(answer.note)),
    h('p', { key: 'when', class: 'small soft' }, `You proposed it ${when(time)}`),
    h('div', { key: 'text', class: 'lines' }, h('span', { class: 'small soft' }, one.way === 'add' ? 'To add at the end' : 'The whole new text'), h('p', { class: 'text' }, clean(text) || 'No text')),
    why && h('div', { key: 'why', class: 'lines' }, h('span', { class: 'small soft' }, 'Why'), h('p', { class: 'text' }, clean(why))),
    line(button(answer ? 'Put it away' : 'Take it back', away, { blocked: blocked() }))];
}
