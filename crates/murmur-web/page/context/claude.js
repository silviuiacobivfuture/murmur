// Claude helps to write a text. It gets the text of the editor and the words of the
// Human, and gives a whole new text, shown as what it would change. Nothing is saved.

function askClaude(doc) {
  const { help } = doc;
  const wish = help.wish.trim();
  const turns = help.text === null ? help.turns : [...help.turns, { wish: help.asked, text: help.text }].slice(-MOST_TURNS);
  const id = [...crypto.getRandomValues(new Uint8Array(8))].map((byte) => byte.toString(16).padStart(2, '0')).join('');
  Object.assign(help, { id, turns, asked: wish, since: now(), failure: null });
  doc.tab = 'claude';
  // The seconds go on while somebody looks.
  const tick = () => {
    if (help.id !== id) return;
    draw();
    setTimeout(tick, 1000);
  };
  setTimeout(tick, 1000);
  const isMine = () => help.id === id;
  act({
    kind: 'context-help', path: 'asks/context', patience: HELP_WAIT, doc,
    body: { ask: 'help', id, of: doc.of, text: shownText(doc), wish, turns, facts: help.facts, folder: help.folder && isOfAgent(doc.of) },
    after: ({ text, note: said, machine }) => {
      if (isMine()) Object.assign(help, { id: null, text, note: said, machine, wish: '' });
    },
    refuse: (failure) => {
      if (!isMine()) return;
      help.id = null;
      if (failure.code !== 'context.help_stopped') help.failure = failure;
      draw();
    },
  }).then((isDone) => {
    // The PIN was asked for and not given.
    if (!isDone && isMine() && !state.overlay) help.id = null;
    draw();
  });
}

function stopClaude(doc) {
  const { help } = doc;
  const { id } = help;
  help.id = null;
  draw();
  askText({ ask: 'stop_help', id }).catch(() => {});
}

function useHelp(doc) {
  const { help, draft, over } = doc;
  const { text } = help;
  const before = { draft, over };
  edit(doc, text);
  help.turns = [...help.turns, { wish: help.asked, text }].slice(-MOST_TURNS);
  Object.assign(help, { text: null, note: '' });
  if (isNarrow()) doc.tab = 'text';
  offerUndo("Claude's text is in the editor, and not saved yet", () => {
    Object.assign(doc, before);
    draw();
  });
}

const checkLine = (id, label, about, isOn, change) => h('label', { key: id, class: 'line check-line' }, h('input', { id, type: 'checkbox', checked: isOn, onchange: (event) => {
  change(event.target.checked);
  draw();
} }), h('span', { class: 'lines grow' }, h('span', { class: 'medium' }, label), h('span', { class: 'small soft' }, about)));

function claudePart(doc) {
  const { help, of } = doc;
  const isBusy = Boolean(help.id);
  const isFirst = help.text === null;
  const wish = help.wish.trim();
  const isLong = lettersOf(wish) > MOST_WISH;
  const reason = blocked() || (!wish && 'Say first what you want') || (isLong && `At most ${MOST_WISH} characters`);
  // Where both are seen, the one main button is that of the editor.
  const main = isNarrow() ? 'primary' : '';
  const send = (event) => {
    if (event.isComposing || !pressedCommand(event) || event.key !== 'Enter') return;
    event.preventDefault();
    event.stopPropagation();
    if (!reason) askClaude(doc);
  };
  const ask = [
    h('label', { key: 'wish', class: 'checked' }, h('span', { class: 'medium' }, isFirst ? 'What do you want the text to say?' : 'What should Claude change?'),
      h('span', { class: 'well field long-field' }, h('textarea', {
        id: 'text-wish', rows: 3, value: help.wish, placeholder: isFirst ? 'In your own words and language' : 'For example: shorter, and add the tests', onkeydown: send, oninput: (event) => {
          help.wish = event.target.value;
          draw();
        },
      }))),
    isFirst && checkLine('text-facts', 'Tell Claude about the room', 'The names, roles and projects of its agents.', help.facts, (isOn) => { help.facts = isOn; }),
    isFirst && isOfAgent(of) && checkLine('text-folder', `Let Claude read the folder of ${titleOf(at(of.agent))}`, 'It cannot change it. Files with passwords stay closed.', help.folder, (isOn) => { help.folder = isOn; }),
  ];
  const askButton = button(isFirst ? 'Ask Claude' : 'Ask again', () => askClaude(doc), { id: 'text-ask', look: isFirst ? main : '', blocked: reason, tip: 'Ask (Ctrl+Enter)' });
  return h('div', { key: 'part', id: 'scroll-text', class: 'scroll text-part' },
    help.failure && h('div', { key: 'failure', class: 'lines', role: 'alert' }, failureLines(help.failure)),
    isBusy ? h('div', { key: 'busy', class: 'lines', role: 'status' }, h('p', { class: 'line medium' }, icon('HOURGLASS', 18, 'agent'), 'Claude writes'),
      h('p', { class: 'text soft' }, clean(help.asked)), note(`For ${span(help.since)}. It can take up to 3 minutes. You can look at other things in this room.`), line(button('Stop', () => stopClaude(doc)))) : [
      !isFirst && [
        help.note && h('p', { key: 'note', class: 'text' }, clean(help.note)),
        diffView(shownText(doc), help.text, 'What Claude would change'),
        h('div', { key: 'use', class: 'line wraps' }, button('Use this text', () => useHelp(doc), { id: 'text-use', look: main, icon: 'CHECK' }), button('Forget it', () => {
          Object.assign(help, { text: null, note: '', turns: [] });
          draw();
        })),
        note('It then stands in the editor. You can change it there before you save it.')],
      ask, h('div', { key: 'ask', class: 'line' }, askButton),
      isFirst && note('Claude gets the text of the editor and your words. murmur saves nothing before you do. It uses your Claude plan.')]);
}
