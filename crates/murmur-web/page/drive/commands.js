// The list of commands that opens with a slash, and how one is run. The list is what the
// Claude of the agent has now. One that cannot run from here stays in it, with the reason.

// Which entry is marked, for the text that it was marked for.
const marked = { text: null, index: 0, isHidden: false };

// As in murmur-proto: a name after the slash, and not a path.
const COMMAND = /^\/([\p{L}\p{N}][\p{L}\p{N}_:.-]*)(?:\s+([\s\S]*))?$/u;
function commandIn(text) {
  const [, name, words = ''] = COMMAND.exec(text) || [];
  return name ? { name, words: words.trim() } : null;
}
// What is typed of a name, as long as nothing follows it.
const partOf = (text) => (/^\/[^\s/]*$/.test(text) ? text.slice(1).toLowerCase() : null);

// Those that begin so first, then those that have it in their name or in what they do.
function fitting(all, part) {
  const rank = ({ name, about }) => {
    const low = name.toLowerCase();
    if (low.startsWith(part)) return 0;
    if (low.includes(part)) return 1;
    return about.toLowerCase().includes(part) ? 2 : 3;
  };
  const isNo = (one) => (isNotHere(one) ? 1 : 0);
  return all.map((one) => [rank(one), one]).filter(([place]) => place < 3)
    .sort(([a, one], [b, other]) => a - b || isNo(one) - isNo(other) || (one.name < other.name ? -1 : 1)).map(([, one]) => one);
}

// murmur has a screen of its own for some.
const isNotHere = ({ usable, screen }) => Boolean(usable.blocked) && !ABOUT_SCREEN[screen];
const whyBlocked = (one) => isNotHere(one) && `${one.usable.blocked.why} ${one.usable.blocked.instead}`;
const SOURCES = { built_in: '', plugin: 'From a plugin', own: 'Your own', mcp: 'From an MCP server' };
const aboutCommand = (one) => ABOUT_SCREEN[one.screen] || whyBlocked(one) || [oneLine(one.about, 200), one.usable.with_words && one.usable.with_words.why, SOURCES[one.source]].filter(Boolean).join(' · ');

function markFor(text) {
  if (marked.text !== text) Object.assign(marked, { text, index: 0, isHidden: false });
  return marked;
}

// Below the text that begins with a slash. Nothing for a text that is a message.
function commandMenu(seat, text, write) {
  const part = partOf(text);
  const typed = commandIn(text);
  if (!seat || (part === null && !typed)) return null;
  const box = (...kids) => h('div', { key: 'commands', class: 'commands' }, kids);
  const say = (glyph, title, about, control) => box(h('div', { class: 'line top' }, icon(glyph, 18), h('div', { class: 'lines grow' }, word(title, 'medium'), about && note(about)), control));
  if (seat.isOff) return say('WIFI_SLASH', `${seat.isOff} cannot be reached`, 'Commands run only while it is there. To send this as a message, put a space before the slash.');
  if (isLockedSeat(seat)) return say('LOCK', 'Your PIN shows the commands', 'A command acts as you in this agent.', button('Unlock', toggleLock, { icon: 'LOCK_OPEN', small: true }));
  const { state: now, failure } = aboutSeat(seat);
  if (failure) return box(h('div', { class: 'lines', role: 'alert' }, failureLines(failure)), line(button('Try again', () => lookAgain(seat), { small: true })));
  if (!now) return say('HOURGLASS', 'Asking which commands it has');
  if (now.problem) return box(h('div', { class: 'lines', role: 'status' }, failureLines(now.problem), note('To send this as a message, put a space before the slash.')));
  if (typed && part === null) {
    const one = now.commands.find(({ name }) => name === typed.name);
    return one ? say(isNotHere(one) ? 'PROHIBIT' : 'CARET_RIGHT', `/${one.name}`, aboutCommand(one)) : noSuch(say, typed.name, seat);
  }
  const mark = markFor(text);
  if (mark.isHidden) return null;
  const list = fitting(now.commands, part);
  if (!list.length) return noSuch(say, part, seat);
  return box(h('div', { key: 'list', id: 'command-list', class: 'command-list', role: 'listbox', 'aria-label': `Commands of ${seat.name}` }, list.map((one, index) => h('button', {
    key: one.name, type: 'button', role: 'option', id: `command-${index}`, 'aria-selected': String(index === mark.index), 'aria-disabled': isNotHere(one) ? 'true' : null,
    class: `row ${index === mark.index ? 'selected' : ''} ${isNotHere(one) ? 'is-blocked' : ''}`,
    onclick: () => take(one, index, write),
  }, icon(isNotHere(one) ? 'PROHIBIT' : 'CARET_RIGHT', 16), h('span', { class: 'lines grow' }, word(`/${one.name}`, 'medium'), h('span', { class: 'small soft wrapped' }, aboutCommand(one)))))),
  h('p', { key: 'keys', class: 'small soft' }, isTouch.matches ? 'Tap one. Then you can add words, and send it.' : 'Arrows choose, Tab takes it, Enter runs it.'));
}

const noSuch = (say, name, seat) => say('WARNING', `${seat.name} has no command /${oneLine(name, 60)}`, 'To send this as a message, put a space before the slash.');

// Puts the command into the field. It runs with Send, so that words can follow.
function take(one, index, write) {
  marked.index = index;
  if (isNotHere(one)) {
    addDone(`/${one.name} does not run from here. ${whyBlocked(one)}`);
    notices.done.isNo = true;
    draw();
    return;
  }
  write(`/${one.name} `);
  wantFocus('composer');
}

// Returns whether the key was for the list.
function commandKey(event, seat, text, write) {
  const part = partOf(text);
  const { state: now } = (seat && known.get(seat.key)) || {};
  if (part === null || !now || now.problem || isLockedSeat(seat)) return false;
  const mark = markFor(text);
  const list = mark.isHidden ? [] : fitting(now.commands, part);
  if (!list.length) return false;
  const by = { ArrowDown: 1, ArrowUp: -1 }[event.key];
  const one = list[mark.index] || list[0];
  if (by) {
    mark.index = (mark.index + by + list.length) % list.length;
    setTimeout(() => document.getElementById(`command-${mark.index}`)?.scrollIntoView({ block: 'nearest' }));
  } else if (event.key === 'Escape') mark.isHidden = true;
  else if (event.key === 'Tab' && !event.shiftKey) take(one, mark.index, write);
  // A whole name runs with Enter at once.
  else if (isSendKey(event) && (one.name.toLowerCase() !== part || isNotHere(one))) take(one, mark.index, write);
  else return false;
  event.preventDefault();
  event.stopPropagation();
  draw();
  return true;
}

// Runs what was typed. `done` and `failed` are for the text, which stays until it began.
async function runTyped(seat, text, { files = 0, done, failed }) {
  const { name, words } = commandIn(text);
  if (!files && opensScreen(seat, name, words, { done, failed })) return;
  const refuse = (failure) => {
    failed();
    addProblem(`/${name} did not run. Your text is kept`, failure);
  };
  if (files) {
    refuse({ code: '', message: 'a command takes no files', why: 'Claude Code runs commands with words only', fix: 'remove the files, or send them as a message first' });
    return;
  }
  if (!isLockedSeat(seat) && !(known.get(seat.key) || {}).state) await lookAgain(seat);
  const { state: now, failure } = known.get(seat.key) || {};
  if (failure) {
    refuse(failure);
    return;
  }
  const action = seat.action('run', { command: name, words, conversation: now ? now.conversation : '' }, {
    after: (reply) => {
      if (reply.drive === 'restarts') {
        failed();
        askRestart(seat, { tune: tuneOfCommand(now, name, words) }, reply.lines, done);
        return;
      }
      done();
      lookAgain(seat);
    },
    refuse: (why) => {
      // What is shown of it is not true any more.
      if (why.code === 'drive.moved') lookAgain(seat);
      refuse(why);
    },
    failed: `/${name} did not run`,
    // A chat shows it itself. In a pane the result can be out of sight.
    done: layout.isOpen && !seat.one ? `/${name} runs. The chat shows what comes of it` : '',
  });
  // Without the PIN the page does not know the conversation yet. It asks for the PIN first.
  if (now) act(action);
  else {
    failed();
    openOverlay({ ...pinPrompt('unlock'), then: () => lookAgain(seat) });
  }
}

// The same for the field of a chat.
async function runDraft(to, draft) {
  draft.sending = true;
  draw();
  await runTyped(seatOf(to), draft.text, {
    files: draft.files.length,
    done: () => talk.drafts.delete(to),
    failed: () => {
      draft.sending = false;
      draw();
    },
  });
  if (mayFocus()) wantFocus('composer');
}

const tuneOfCommand = (now, name, words) => {
  const tune = { ...((now && now.chosen.agent) || {}) };
  const isUsual = words === (name === 'model' ? 'default' : 'auto');
  if (isUsual) delete tune[name];
  else tune[name] = words;
  return tune;
};
