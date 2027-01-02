// The panel "Usage and status", a smaller context and a new conversation. They are what the
// commands /usage, /status, /compact and /clear are in Claude Code.

// What a command opens here, as `ClaudeScreen::of_command` in murmur-proto.
const SCREEN_OF = { usage: 'usage', cost: 'usage', status: 'status', clear: 'context', new: 'context', reset: 'context', mcp: 'servers', memory: 'memory', skills: 'skills', help: 'skills' };
const ABOUT_SCREEN = {
  context: 'Begins a new conversation. The agent keeps its name, room, roles, tasks and notes. murmur asks you first.',
  usage: 'Shows the context, the use of your plan and the cost.',
  status: 'Shows the model, the folder, the account and the MCP servers.',
  servers: 'Shows the MCP servers. You add, change, test and turn them off there.',
  memory: 'Shows the CLAUDE.md files. You read and change them there.',
  skills: 'Shows the skills and the commands that the agent has.',
};
const ACCOUNTS = { plan: 'A Claude account', key: 'An API key, which pays for each use', cloud: 'A cloud provider, which pays for each use', nobody: 'Nobody is logged in' };
const SERVER_STATES = { connected: ['CHECK_CIRCLE', 'Connected', 'good'], pending: ['HOURGLASS', 'It connects', 'plain'], failed: ['WARNING_CIRCLE', 'Not connected', 'bad'], 'needs-auth': ['KEY', 'It needs a login', 'warn'], disabled: ['CIRCLE_DASHED', 'Off', 'plain'], unapproved: ['HAND_PALM', 'It waits for a yes', 'warn'] };

const openUsage = (seat, first = 'usage') => withScript(limitsScript, ({ usedTexts }) => {
  openOverlay({ kind: 'usage', isSheet: true, seat, first, texts: usedTexts, view: usageView });
  if (!isLockedSeat(seat) && !seat.isOff) lookAgain(seat);
});

function fillLine(name, percent, text) {
  const { tone, glyph, word: full } = fillOf(percent || 0);
  return h('div', { key: name, class: `lines fill ${tone}` },
    h('div', { class: 'line wraps' }, grow(word(name, 'medium'), full && badge(glyph, full, tone)), percent !== null && h('span', { class: 'medium' }, `${percent}%`)),
    percent !== null && progress(percent / 100, name), h('p', { class: 'small soft' }, text));
}

function planLines(plan) {
  if (plan.none) return h('div', { key: 'plan', class: 'line top' }, icon('COINS', 18), h('div', { class: 'lines grow' }, word(`Plan: ${NO_PLAN[plan.none][0]}`, 'medium'), note(NO_PLAN[plan.none][1])));
  const isOld = now() - plan.at >= OLD_PLAN;
  return [
    PLAN_WINDOWS.map(([kind, name]) => {
      const one = windowOf(plan, kind);
      if (!one || one === 'over') return fillLine(name, null, one ? WINDOW_OVER : NO_WINDOW);
      return fillLine(name, one.percent, one.resets ? `It begins again ${exact(one.resets).slice(0, -3)}.` : 'Claude did not say when it begins again.');
    }),
    h('p', { key: 'age', class: 'line top small soft' }, icon(isOld ? 'CLOCK' : 'USER', 14), h('span', null, `Claude said so ${when(plan.at)}. ${isOld ? `${OLD_PLAN_NOTE} ` : ''}${PLAN_NOTE}`)),
  ];
}

function spentLine(name, one, { usedWords, costWords, sub }) {
  return h('div', { key: name, class: 'lines' }, word(name, 'medium'), h('p', { class: 'small' }, usedWords(one)),
    sub(one.subagents) && h('p', { class: 'small soft' }, `Subagents: ${sub(one.subagents)}.`), one.cost && h('p', { class: 'small soft' }, costWords(one)));
}

function usageView(sheet) {
  const { seat, first, texts } = sheet;
  const found = agentAt(seat.who);
  if (!found) return [overlayTitle('Usage and status'), note(`${seat.who} is not enabled now.`)];
  const isShut = isLockedSeat(seat);
  const { state: known_, failure } = isShut ? {} : aboutSeat(seat);
  const { used, about } = known_ || {};
  const context = (used && used.context) || contextOf(found);
  const why = blocked() || (seat.isOff && `${seat.isOff} cannot be reached`) || (known_ && known_.problem && clean(known_.problem.message));
  const usage = section('usage', 'Usage', null, h('div', { class: 'block' },
    fillLine('Context', contextPercent(context), texts.contextWords(context)),
    line(button('Compact', () => compact(seat), { icon: 'ARROWS_DOWN_UP', small: true, tip: 'A summary takes the place of the conversation (/compact)', blocked: why }),
      button('New conversation', () => askFresh(seat), { icon: 'PLUS', small: true, tip: ABOUT_SCREEN.context, blocked: why })),
    planLines(planOf(found))),
  used && h('div', { class: 'block' }, [['This conversation', used.talk], ['Today', used.today], ['In all', used.all]].map(([name, one]) => spentLine(name, one, texts)), used.all.cost && note(texts.MONEY_NOTE)));
  const status = about && section('status', 'Status', null, h('div', { class: 'block' }, h('dl', { class: 'facts' }, [
    ['Model', tuneWords(known_.now)], ['Folder', oneLine(about.folder, 300)], ['Claude Code', oneLine(about.version, 40)], ['Account', ACCOUNTS[about.account] || 'Claude Code does not say it'],
  ].map(([name, text]) => h('div', { key: name, class: 'value' }, h('dt', { class: 'value-name soft' }, name), h('dd', { class: 'grow text' }, text || 'Not known')))),
  h('div', { class: 'line' }, grow(word('MCP servers', 'medium')), button('Open', () => openServers(seat), { small: true, tip: 'Add, change, test and turn them off (/mcp)' })), !about.knows_servers ? note('Not known. The Claude of this agent did not say so yet.') : !about.servers.length ? note('None.')
    : h('div', { class: 'lines servers' }, about.servers.map(([name, how]) => h('div', { key: name, class: 'line' }, h('span', { class: 'cut grow' }, oneLine(name, 80)), badge(...(SERVER_STATES[how] || ['CIRCLE_DASHED', 'Not known', 'plain'])))))));
  return [
    overlayTitle(`Usage and status: ${seat.name}`),
    h('div', { key: 'all', class: 'scroll usage' },
      seat.isOff && h('p', { key: 'off', class: 'line top warn', role: 'status' }, icon('WIFI_SLASH', 16, 'own'), h('span', null, `${seat.isOff} cannot be reached. These are the last values.`)),
      isShut && h('div', { key: 'locked', class: 'line' }, icon('LOCK', 16), h('span', { class: 'grow' }, 'Your PIN shows the cost and the status.'), button('Unlock', () => openOverlay({ ...pinPrompt('unlock'), then: () => openUsage(seat, first) }), { small: true })),
      failure && h('div', { key: 'failure', role: 'alert', class: 'lines' }, failureLines(failure), line(button('Try again', () => lookAgain(seat), { small: true }))),
      first === 'status' ? [status, usage] : [usage, status],
      !isShut && !failure && !seat.isOff && !known_ && note('Asking its machine')),
  ];
}

const openServers = (seat) => withScript(partsScript, (made) => made.openParts(seat, 'servers'));
const openMemory = (seat) => withScript(partsScript, (made) => made.openParts(seat, 'memory'));
const openSkills = (seat) => withScript(partsScript, (made) => made.openSkills(seat));

// From a menu or the panel. What comes of it stands in the chat.
function compact(seat) {
  if (state.overlay && state.overlay.kind === 'usage') state.overlay = null;
  runTyped(seat, '/compact', {
    done: () => {
      addDone(`${seat.name} makes its context smaller when its turn is over`);
      draw();
    },
    failed: draw,
  });
}

// One question, then the order. `done` and `failed` are for a typed text.
async function askFresh(seat, words = '', { done = () => {}, failed = () => {} } = {}) {
  if (isLockedSeat(seat)) {
    failed();
    openOverlay({ ...pinPrompt('unlock'), then: () => askFresh(seat, words, { done, failed }) });
    return;
  }
  // The question is about the conversation of now.
  await lookAgain(seat);
  const { state: known_, failure } = known.get(seat.key) || {};
  const unchanged = `${seat.name} is in the same conversation as before`;
  if (!known_ || failure) {
    failed();
    if (failure) addProblem(unchanged, failure);
    return;
  }
  const send = (sure) => act(seat.action('fresh', { conversation: known_.conversation, ...(words && { words }), ...(sure && { sure }) }, {
    failed: unchanged, done: `${seat.name} begins a new conversation when its turn is over`,
    after: (reply) => {
      if (reply.drive === 'asks') {
        failed();
        openOverlay(askChange({ title: `Begin a new conversation in ${seat.name}?`, effects: { title: 'What happens:', lines: reply.lines }, yes: 'Begin it', run: () => send(true) }));
        return;
      }
      done();
      lookAgain(seat);
    },
    refuse: (why) => {
      failed();
      addProblem(unchanged, why);
    },
  }));
  send(false);
}

// Returns whether a typed command is one of these and not one for the Claude.
function opensScreen(seat, name, words, ends) {
  const screen = !seat.one && SCREEN_OF[name];
  if (!screen) return false;
  if (screen === 'context') {
    // A machine with an older murmur does not know it, and says so itself.
    const { state: known_ } = known.get(seat.key) || {};
    const one = known_ && known_.commands.find((other) => SCREEN_OF[other.name] === 'context');
    if (one && !one.screen) return false;
    askFresh(seat, words, ends);
    return true;
  }
  if (words) return false;
  ends.done();
  const own = { servers: openServers, memory: openMemory, skills: openSkills }[screen];
  if (own) own(seat);
  else openUsage(seat, screen);
  return true;
}
