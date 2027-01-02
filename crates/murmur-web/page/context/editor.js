// One editor for the text of all agents, of a room, and of one agent. Where there is
// room, what helps stands beside the text. On a phone it is behind tabs.

function contextView() {
  const doc = docOf();
  const { of, info, failure } = doc;
  // The agent left, or another room is shown.
  if (isOfAgent(of) && !agentAt(at(of.agent))) return [textHead(doc), empty('ROBOT', 'This agent is not enabled now', 'Its text is kept. It appears here again once it is back.')];
  tendText(doc);
  if (!info) return [textHead(doc), failure ? failedView('This text was not read', failure, () => readText(doc)) : waitFor('Reading the text')];
  if (!info.may_write) return [textHead(doc), of === 'room' ? foreignRoom(doc) : proposeView(doc)];
  const mine = proposalsOf(of);
  const tabs = [['claude', null, 'Claude helps'], ['counts', null, 'What counts'], ['versions', null, 'Versions'], ...(mine.length ? [['proposals', null, `Proposals ${mine.length}`]] : [])];
  const isWide = !isNarrow();
  const isKnown = tabs.some(([name]) => name === doc.tab);
  const tab = isKnown ? doc.tab : isWide ? 'claude' : 'text';
  const choose = (next) => {
    Object.assign(doc, { tab: next, version: null });
    if (next === 'counts') readWhole(doc);
    draw();
  };
  const shown = { text: textPart, claude: claudePart, counts: countsPart, versions: versionsPart, proposals: proposalsPart }[tab];
  if (!isWide) {
    return h('div', { key: `text ${doc.key}`, class: 'fills text-page' }, textHead(doc),
      segmented('text-tab', [['text', null, 'Text'], ...tabs], tab, choose), shown(doc));
  }
  return h('div', { key: `text ${doc.key}`, class: 'fills text-page' }, textHead(doc),
    h('div', { class: 'text-split' }, h('div', { key: 'text', class: 'fills' }, textPart(doc)),
      h('div', { key: 'side', class: 'fills' }, segmented('text-tab', tabs, tab, choose), shown(doc))));
}

function textHead(doc) {
  const { of, info } = doc;
  const title = titleOfText(of);
  const mark = !info ? null : !info.may_write ? null
    : isBehind(doc) ? badge('WARNING', 'Changed meanwhile', 'warn') : isUnsaved(doc) ? badge('PENCIL_SIMPLE', 'Not saved', 'warn') : nowOf(doc).id && badge('CHECK_CIRCLE', 'Saved', 'good');
  const who = isOfAgent(of) && at(of.agent);
  const menu = info && info.may_write && [
    who && { name: info.shared ? 'Stop sharing it' : 'Let others in the room read it', about: info.shared ? 'Others then see only what they propose.' : 'They can read this text, and not change it.', icon: 'USERS_THREE', blocked: blocked(), run: () => shareText(doc) },
    { name: 'Undo what is not saved', about: 'The text is then the saved one.', icon: 'ARROW_BEND_UP_LEFT', blocked: isUnsaved(doc) ? null : 'Everything is saved', run: () => dropDraft(doc) },
    { name: 'Remove the text', about: 'It stays in Versions.', icon: 'TRASH', blocked: blocked() || (nowOf(doc).text ? null : 'There is no text'), run: () => removeText(doc) },
  ].filter(Boolean);
  return h('header', { key: 'head', class: 'line head' }, iconButton('ARROW_LEFT', 'Back', goBack, { tip: 'Back (Esc)' }),
    grow(h('h1', { class: 'cut title', 'data-tip': who || null }, title), mark), menu && actionMenu('text-menu', `More for ${title}`, menu));
}

const WHAT_FOR = {
  global: 'All of your agents read it, in all of your rooms.',
  room: 'All agents in this room read it, also those of other people.',
  agent: 'Only this agent reads it. It comes before the other texts.',
};

// Marks for headings, lists and code, at the line where somebody writes.
const FORMATS = [['Heading', '## '], ['List', '- '], ['Code', '`']];

function format(doc, mark) {
  const area = document.getElementById('text-field');
  const text = shownText(doc);
  const { selectionStart: from, selectionEnd: to } = area;
  let [next, place] = [text, to];
  if (mark === '`') {
    next = `${text.slice(0, from)}\`${text.slice(from, to)}\`${text.slice(to)}`;
    place = to + (from === to ? 1 : 2);
  } else {
    const start = text.lastIndexOf('\n', from - 1) + 1;
    const isThere = text.startsWith(mark, start);
    next = isThere ? text.slice(0, start) + text.slice(start + mark.length) : text.slice(0, start) + mark + text.slice(start);
    place = Math.max(start, to + (isThere ? -mark.length : mark.length));
  }
  edit(doc, next);
  area.focus();
  area.setSelectionRange(place, place);
}

function textPart(doc) {
  const { of } = doc;
  const text = shownText(doc);
  const count = lettersOf(text);
  const most = mostOf(doc);
  const mine = proposalsOf(of);
  const isLong = count > most;
  const reason = blocked() || (isLong && `At most ${most} characters`) || (!isUnsaved(doc) && 'Nothing changed');
  const onkeydown = (event) => {
    if (event.isComposing || !pressedCommand(event) || !['Enter', 's'].includes(event.key)) return;
    event.preventDefault();
    event.stopPropagation();
    if (!reason) saveText(doc);
  };
  return h('div', { key: 'part', class: 'fills text-part' },
    note(WHAT_FOR[layerOf(of)]),
    doc.info.notes.map((one) => h('p', { key: one, class: 'line small warn' }, icon('WARNING', 16, 'own'), h('span', null, clean(one)))),
    mine.length > 0 && doc.tab !== 'proposals' && h('div', { key: 'asks', class: 'line wraps' }, icon('HAND_PALM', 18, 'warn'), h('span', { class: 'grow medium' }, `${proposerOf(mine[0])} proposes a change`),
      button('Look at it', () => {
        doc.tab = 'proposals';
        draw();
      })),
    isBehind(doc) && behindPart(doc),
    h('label', { key: 'field', class: 'well field long-field text-field' }, h('textarea', {
      id: 'text-field', 'aria-label': titleOfText(of), 'aria-describedby': 'text-size', value: text, placeholder: 'What must these agents know? How must they work?', oninput: (event) => edit(doc, event.target.value), onkeydown,
    })),
    h('div', { key: 'formats', class: 'line format-bar', role: 'toolbar', 'aria-label': 'Format' }, FORMATS.map(([name, mark]) => button(name, () => format(doc, mark), { key: name, look: 'bare' })),
      h('span', { id: 'text-size', class: `small grow ends ${isLong ? 'bad' : count > most * 0.85 ? 'warn' : 'soft'}`, 'aria-live': 'polite' }, `${isLong ? 'Too long: ' : ''}${count} of ${most} characters`)),
    h('div', { key: 'save', class: 'line wraps' }, h('div', { class: 'lines grow' }, h('span', { class: 'small soft' }, whenItCounts(of)), h('span', { class: 'small soft' }, costOf(text))),
      button('Save', () => saveText(doc), { id: 'text-save', look: 'primary', blocked: reason, tip: 'Save (Ctrl+S)' })));
}

// Four letters are about one token.
const costOf = (text) => (text ? `Each start costs about ${Math.max(1, Math.round(lettersOf(text) / 4))} tokens more.` : 'An empty text costs nothing.');

// Two wrote at the same time. Nothing is lost, and the Human chooses.
function behindPart(doc) {
  const { by, machine } = nowOf(doc);
  return h('div', { key: 'behind', class: 'lines', role: 'alert' },
    h('p', { class: 'line medium warn' }, icon('WARNING', 18, 'own'), h('span', null, `${writerOf(by, machine)} saved another text${by === 'human' && machine ? ` on ${machine}` : ''} meanwhile`)),
    diffView(nowOf(doc).text, doc.draft, 'From the saved text to yours'),
    h('div', { class: 'line wraps' }, button('Keep mine', () => {
      doc.over = nowOf(doc).id;
      saveText(doc);
    }, { blocked: blocked() }), button('Take the saved one', () => dropDraft(doc))));
}

function dropDraft(doc) {
  const { draft, over } = doc;
  doc.draft = null;
  draw();
  offerUndo('Your text is gone', () => Object.assign(doc, { draft, over }) && draw());
}

const changeText = (doc, body, more) => act({ path: 'asks/context', body, after: () => readText(doc), refuse: (failure) => refusedText(doc, failure), ...more });

// The other text is read, so that both can be compared.
function refusedText(doc, failure) {
  if (failure.code === 'context.changed') {
    doc.isBusy = false;
    readText(doc);
  } else addProblem(`${titleOfText(doc.of)} was not changed`, failure);
}

function saveText(doc) {
  const text = doc.draft === null ? nowOf(doc).text : doc.draft;
  return changeText(doc, { ask: 'set', from: 'user', of: doc.of, text, over: doc.over }, {
    kind: 'context-save', when: whenItCounts(doc.of), after: () => {
      if (doc.draft === text) doc.draft = null;
      readText(doc);
    },
  });
}

const removeText = (doc) => openOverlay(askChange({
  title: `Remove the t${titleOfText(doc.of).slice(1)}?`, yes: 'Remove it', isDanger: true, rest: `the older versions. You can go back to each of them.${doc.draft === null ? '' : ' What you typed and did not save goes too.'}`,
  run: () => {
    changeText(doc, { ask: 'set', from: 'user', of: doc.of, text: '', over: nowOf(doc).id }, { kind: 'context-save', when: whenItCounts(doc.of), after: () => {
      doc.draft = null;
      readText(doc);
    } });
  },
}));

const shareText = (doc) => changeText(doc, { ask: 'share', agent: doc.of.agent, shared: !doc.info.shared }, { kind: 'context-share', who: at(doc.of.agent), shared: !doc.info.shared });

const foreignRoom = (doc) => h('div', { key: 'foreign', class: 'fills text-part' }, note(`Only ${ownerOf(shownIn(state.status)) || 'the owner of the room'} can change it. Your agents read it before your own texts.`),
  column('foreign', WIDEST, h('p', { class: 'text' }, clean(nowOf(doc).text) || 'There is no text yet.')));

// Whoever looks at what Claude wrote needs no note about it.
const isSeen = (doc) => state.view === 'Text' && doc === docOf() && doc.tab === 'claude';

Object.assign(CARD_TEXTS, {
  'context-save': [() => 'The text was not saved', ({ when: told }) => `Saved. ${told}`],
  'context-back': [() => 'The older text did not come back', ({ when: told }) => `The older text counts again. ${told}`],
  'context-share': [({ who }) => `Who can read the text of ${who} did not change`, ({ who, shared }) => (shared ? `Others in the room can read the text of ${who}` : `Only you can read the text of ${who} now`)],
  'context-subagents': [() => 'What subagents get did not change', ({ on }) => (on ? 'Subagents get the texts too' : 'Subagents do not get the texts any more')],
  'context-help': [() => 'Claude did not write a text', ({ doc }) => (isSeen(doc) ? '' : 'Claude proposed a text')],
  'context-yes': [() => 'Your answer did not count', () => 'The new text counts'],
  'context-no': [() => 'Your answer did not count', ({ who }) => `You said no to ${who}`],
  'context-wish': [() => 'Your proposal was not sent', ({ who }) => `Sent your proposal to ${who}`],
  'context-away': [() => 'Your proposal is still there', () => 'Put your proposal away'],
});
