// The terminal as a view: its lines, the keys, and what there is to say about it. The
// lines are not drawn with the rest of the page, since they change much more often.

const shownTerminal = () => terminals.get(state.machine);
const live = { place: null, shell: null, nodes: new WeakMap(), waits: false, ctrl: false, watcher: null };

const colourClass = (value, kind) => (typeof value === 'number' ? `${kind}${value}` : '');
function runOf(text, look, isWide) {
  const { inverse } = look;
  const front = inverse ? look.bg : look.fg;
  const back = inverse ? look.fg : look.bg;
  const kinds = [colourClass(front, 'f'), colourClass(back, 'b'), inverse && front === null && 'f-page', inverse && back === null && 'b-text',
    ...['bold', 'dim', 'italic', 'under', 'strike', 'hidden'].map((name) => look[name] && `t-${name}`), isWide && 't-wide'].filter(Boolean);
  const css = { ...(typeof front === 'string' && { color: front }), ...(typeof back === 'string' && { 'background-color': back }) };
  return kinds.length || Object.keys(css).length ? h('span', { class: kinds.join(' '), css }, text) : text;
}

// Each line keeps its element, and gets a new one only when it changed.
function nodeOf(screen, item) {
  const known = live.nodes.get(item);
  if (known && known.turn === item.turn) return known.node;
  const runs = [];
  let end = item.cells.length;
  while (end > 0 && item.cells[end - 1] === BLANK) end -= 1;
  let from = 0;
  while (from < end) {
    const { look, width } = item.cells[from];
    let to = from + 1;
    if (width === 1) while (to < end && item.cells[to].look === look && item.cells[to].width === 1) to += 1;
    const text = item.cells.slice(from, to).map((cell) => cell.text).join('');
    if (width) runs.push(runOf(text, look, width === 2));
    from = to;
  }
  const node = h('div', { class: 'term-line' }, runs.length ? runs : '\u00a0');
  if (known) known.node.replaceWith(node);
  live.nodes.set(item, { node, turn: item.turn });
  return node;
}

function showScreen(shell) {
  if (shell !== live.shell || live.waits) return;
  live.waits = true;
  requestAnimationFrame(() => {
    live.waits = false;
    if (live.shell === shell && live.place && live.place.isConnected) drawScreen(shell);
  });
}

function drawScreen({ screen, ended }) {
  const { place } = live;
  const lines = place.querySelector('.term-lines');
  const cursor = place.querySelector('.term-cursor');
  const isAtEnd = place.scrollHeight - place.scrollTop - place.clientHeight < 8;
  const past = screen.other ? [] : screen.past;
  const wanted = [...past, ...screen.lines].map((item) => nodeOf(screen, item));
  const kept = new Set(wanted);
  for (const node of [...lines.childNodes]) if (!kept.has(node)) node.remove();
  wanted.forEach((node, index) => { if (lines.childNodes[index] !== node) lines.insertBefore(node, lines.childNodes[index] || null); });
  const { row, column } = screen.cursor;
  cursor.hidden = ended || !screen.modes.shows;
  cursor.style.setProperty('left', `${column}ch`);
  cursor.style.setProperty('top', `calc(var(--term-line) * ${past.length + row})`);
  if (isAtEnd) place.scrollTop = place.scrollHeight;
}

// Called after every drawing: gives the lines their place and their size.
function tendTerminal() {
  if (state.phase === 'unpaired') {
    for (const shell of [...terminals.values()]) closeTerminal(shell);
    return;
  }
  const place = document.getElementById('terminal-screen');
  const shell = shownTerminal();
  if (!place || !shell) {
    Object.assign(live, { place: null, shell: null });
    if (live.watcher) live.watcher.disconnect();
    return;
  }
  if (live.place !== place || live.shell !== shell) {
    Object.assign(live, { place, shell, nodes: new WeakMap() });
    place.querySelector('.term-lines').replaceChildren();
    if (live.watcher) live.watcher.disconnect();
    live.watcher = new ResizeObserver(() => fitTerminal());
    live.watcher.observe(place);
    fitTerminal();
    drawScreen(shell);
    place.scrollTop = place.scrollHeight;
  }
  if (!shell.id && !shell.opening && !shell.failure) beginTerminal(shell);
}

function fitTerminal() {
  const { place, shell } = live;
  if (!place || !place.isConnected) return;
  const probe = place.querySelector('.term-probe').getBoundingClientRect();
  const style = getComputedStyle(place);
  const wide = place.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
  const high = place.clientHeight - parseFloat(style.paddingTop) - parseFloat(style.paddingBottom);
  if (!probe.width || wide <= 0 || high <= 0) return;
  resizeTerminal(shell, Math.max(20, Math.min(500, Math.floor(wide / (probe.width / 10)))), Math.max(5, Math.min(300, Math.floor(high / probe.height))));
  drawScreen(shell);
  place.scrollTop = place.scrollHeight;
}

// The field keeps one letter, so that a phone tells when it is deleted.
const KEEPS = '\u200b';
const send = (shell, text) => {
  typeIn(shell, text);
  if (live.place) live.place.scrollTop = live.place.scrollHeight;
};
function pressIn(shell, event) {
  const { screen } = shell;
  if (event.key === 'Escape' && event.shiftKey) {
    event.preventDefault();
    event.stopPropagation();
    document.getElementById('terminal-back').focus({ focusVisible: true });
    return;
  }
  event.stopPropagation();
  if (event.isComposing || event.key === 'Unidentified' || event.key === 'Process') return;
  const isCommand = event.ctrlKey && (event.shiftKey || (event.key === 'c' && String(getSelection())));
  if (isCommand && /^[cv]$/i.test(event.key)) return;
  if (event.ctrlKey && event.key === 'v' && !event.shiftKey) return;
  const text = keyText({ key: event.key, ctrlKey: event.ctrlKey || live.ctrl, altKey: event.altKey, shiftKey: event.shiftKey, metaKey: event.metaKey }, screen.modes.arrows);
  if (text === null) return;
  event.preventDefault();
  dropCtrl();
  send(shell, text);
}

function dropCtrl() {
  if (!live.ctrl) return;
  live.ctrl = false;
  draw();
}

// What a phone writes comes without keys.
function takeInput(shell, field) {
  const { value } = field;
  if (value === KEEPS) return;
  const text = value.replaceAll(KEEPS, '');
  field.value = KEEPS;
  if (!value.length) send(shell, '\x7f');
  else if (text) {
    const typed = live.ctrl && [...text].length === 1 ? keyText({ key: text, ctrlKey: true }) : text.replace(/\n/g, '\r');
    dropCtrl();
    send(shell, typed || '');
  }
}

// Several lines run at once where the program there does not mark what is pasted.
function pasteIn(shell, raw) {
  const { pastes } = shell.screen.modes;
  const go = () => {
    send(shell, pasted(raw, pastes));
    wantFocus('terminal-input');
  };
  if (pastes || !/[\r\n]./.test(raw.trim())) go();
  else openOverlay(askChange({ title: 'Paste several lines?', code: raw, effects: { title: 'Good to know:', lines: ['Each line runs at once, before you can look at it there.'] }, yes: 'Paste', run: go }));
}

async function readPaste(shell) {
  try {
    pasteIn(shell, await navigator.clipboard.readText());
  } catch {
    addProblem('Nothing was pasted', { message: 'the browser did not give the text', why: 'it asks you first, and needs a secure connection', fix: 'use the paste of your keyboard' });
  }
}

const KEY_ROW = [['Esc', 'Escape'], ['Tab', 'Tab'], ['←', 'ArrowLeft', 'Left'], ['↑', 'ArrowUp', 'Up'], ['↓', 'ArrowDown', 'Down'], ['→', 'ArrowRight', 'Right']];
function keyRow(shell) {
  const press = (key) => () => {
    send(shell, keyText({ key, ctrlKey: live.ctrl }, shell.screen.modes.arrows) || '');
    dropCtrl();
    wantFocus('terminal-input');
  };
  const key = (label, name, run, more) => h('button', { type: 'button', class: 'term-key', 'aria-label': name, onclick: run, ...more }, label);
  return h('div', { key: 'keys', class: 'term-keys', role: 'group', 'aria-label': 'Keys that a phone does not have' },
    key('Ctrl', 'Ctrl, for the next key', () => {
      live.ctrl = !live.ctrl;
      wantFocus('terminal-input');
    }, { 'aria-pressed': String(live.ctrl) }),
    key('^C', 'Ctrl and C', () => {
      send(shell, '\x03');
      wantFocus('terminal-input');
    }),
    KEY_ROW.map(([label, name, spoken]) => key(label, spoken || name, press(name))),
    key('|', 'Vertical bar', () => {
      send(shell, '|');
      wantFocus('terminal-input');
    }),
    navigator.clipboard && navigator.clipboard.readText && key('Paste', 'Paste', () => readPaste(shell)));
}

// What is to be said above the lines, with the way on: { icon, tone, words, action }.
function noticeOf(shell, machine) {
  const again = () => {
    terminals.set(shell.machine, newTerminal(shell.machine));
    wantFocus('terminal-input');
  };
  const anew = () => (isLocked() ? openOverlay({ ...pinPrompt('unlock'), then: again }) : again());
  const newOne = button('Open a new one', anew, { id: 'terminal-new', icon: 'PLUS', blocked: blocked() || (machine.online ? null : `${machine.name} is offline`) });
  if (shell.ended) return ['CIRCLE_DASHED', 'plain', shell.failure && shell.failure.code === 'ssh.not_allowed' ? 'Terminals are forbidden there now' : 'This terminal is closed', newOne];
  if (shell.failure) return ['WARNING_CIRCLE', 'bad', `${shell.failure.message}. ${shell.failure.fix}`, button('Try again', anew, { id: 'terminal-new', icon: 'ARROWS_CLOCKWISE', blocked: blocked() })];
  if (shell.away) return ['WIFI_SLASH', 'warn', `Not connected: ${shell.away.message}. The terminal waits for a minute.`, null];
  if (shell.locked) {
    return ['LOCK', 'warn', 'Nobody typed for ten minutes. What runs there goes on.', button('Unlock', () => {
      const renew = () => renewTerminal(shell);
      if (isLocked()) openOverlay({ ...pinPrompt('unlock'), then: renew });
      else renew();
    }, { id: 'terminal-unlock', icon: 'LOCK_OPEN', blocked: blocked() })];
  }
  return shell.id ? null : ['HOURGLASS', 'plain', 'Opening the terminal', null];
}

function terminalView() {
  const machine = machineById(state.machine);
  const shell = shownTerminal();
  const back = iconButton('ARROW_LEFT', 'Back', goBack, { id: 'terminal-back', tip: 'Back. The terminal goes on for a minute' });
  if (!machine || !shell) return [h('header', { class: 'line head' }, back, h('h1', { class: 'title grow' }, 'Terminal')), empty('KEYBOARD', 'No terminal is open', 'Open one on the page of a machine.', button('Machines', () => openView('Machines')))];
  const says = noticeOf(shell, machine);
  const title = shell.user ? `${oneLine(shell.user, 40)}@${machine.name}` : machine.name;
  const isHidden = isLocked() || shell.locked;
  return h('div', { key: `terminal ${shell.number}`, class: 'fills terminal' },
    h('header', { class: 'line head' }, back, h('h1', { class: 'cut title grow' }, title),
      button('Close', () => leaveTerminal(shell), { id: 'terminal-close', icon: 'X', bareIcon: isPhone(), tip: 'Ends the shell and what runs in it' })),
    says && h('div', { key: 'says', class: 'line wraps term-says', role: 'status' }, icon(says[0], 18, says[1]), h('p', { class: 'grow' }, says[2]), says[3]),
    isLocked() && !shell.locked && h('div', { key: 'locked', class: 'line wraps term-says' }, icon('LOCK', 18), h('p', { class: 'grow' }, 'This page is locked, so it does not show the terminal.'), button('Unlock', () => openOverlay({ ...pinPrompt('unlock'), then: () => wantFocus('terminal-input') }), { id: 'page-unlock', icon: 'LOCK_OPEN', blocked: blocked() })),
    h('div', { key: 'screen', class: `term-field ${isHidden ? 'hides' : ''}`, onclick: () => { if (!String(getSelection())) document.getElementById('terminal-input').focus({ preventScroll: true }); } },
      h('div', { id: 'terminal-screen', class: 'term-screen', 'data-kept': '', role: 'log', 'aria-label': `Terminal of ${machine.name}`, tabindex: 0 },
        h('span', { class: 'term-probe', 'aria-hidden': 'true' }, 'MMMMMMMMMM'), h('div', { class: 'term-lines' }), h('span', { class: 'term-cursor', 'aria-hidden': 'true' })),
      inputOf(shell, machine)),
    isTouch.matches ? keyRow(shell) : h('p', { key: 'hint', class: 'small soft' }, 'Shift+Escape leaves the terminal. Ctrl+Shift+C copies, Ctrl+V pastes.'));
}

// It is made once and stays, since a phone writes into it bit by bit.
function inputOf(shell, machine) {
  const input = h('textarea', { id: 'terminal-input', key: 'input', 'data-kept': '', class: 'term-input', rows: 1, 'aria-label': `Type into the terminal of ${machine.name}. Shift and Escape leaves it.`,
    autocomplete: 'off', autocapitalize: 'none', autocorrect: 'off', spellcheck: 'false', enterkeyhint: 'enter', value: KEEPS,
    onkeydown: (event) => pressIn(shell, event), oninput: (event) => { if (!event.isComposing) takeInput(shell, event.target); } });
  input.addEventListener('compositionend', (event) => takeInput(shell, event.target));
  input.addEventListener('paste', (event) => {
    event.preventDefault();
    pasteIn(shell, event.clipboardData.getData('text/plain'));
  });
  return input;
}

terminalScript.made = { terminalView, tendTerminal, openTerminal, hasTerminal };
