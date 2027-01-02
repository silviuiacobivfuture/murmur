// What agents, tasks and projects used. murmur has no prices of its own: an amount is what
// Claude Code estimates, and it always says so.

const USED_SOURCE = 'These are the numbers that Claude reported for each turn. Turns from before murmur counted are not in them.';
const MONEY_NOTE = 'The amount is an estimate of Claude Code, and not a bill. On a plan you do not pay this amount.';
const NO_MONEY = 'The cost is not known. Claude Code gave no estimate.';

// As `short` in murmur-proto.
function shortCount(count) {
  const [unit, letter] = count >= 1e9 ? [1e9, 'G'] : count >= 1e6 ? [1e6, 'M'] : count >= 1e3 ? [1e3, 'k'] : [0];
  if (!unit) return String(count);
  const tenths = Math.floor(count / (unit / 10));
  return `${tenths < 100 && tenths % 10 ? `${Math.floor(tenths / 10)}.${tenths % 10}` : Math.floor(tenths / 10)} ${letter}`;
}
const allTokens = ({ input = 0, output = 0, cache_read: read = 0, cache_write: write = 0 }) => input + output + read + write;
const sumTokens = (models) => Object.values(models || {}).reduce((sum, one) => Object.fromEntries(['input', 'output', 'cache_read', 'cache_write'].map((key) => [key, (sum[key] || 0) + (one[key] || 0)])), {});

function usedWords({ models, turns = 0, unknown = 0 }) {
  if (turns <= unknown) return 'Not known. murmur counted no turn yet.';
  const { input = 0, output = 0, cache_read: read = 0, cache_write: write = 0 } = sumTokens(models);
  return `${shortCount(input + write)} read, ${shortCount(output)} written, ${shortCount(read)} from the cache.${unknown ? ` ${plural(unknown, 'turn', 'turns')} without a number.` : ''}`;
}
function dollars(micros) {
  if (micros > 0 && micros < 10000) return 'less than $0.01';
  return `about $${Math.floor(micros / 1e6)}.${two(Math.floor((micros % 1e6) / 1e4))}`;
}
const costWords = ({ cost }) => (cost ? `Estimate of Claude Code: ${dollars(cost.micros)}.${cost.unsure ? ' One of its models has no known price.' : ''}` : NO_MONEY);
function contextWords(context) {
  const tokens = context ? allTokens(context.tokens || {}) : 0;
  if (!tokens) return 'Not known until the next answer of Claude.';
  const { window: fits } = context;
  return fits ? `${shortCount(tokens)} of ${shortCount(fits)}, ${Math.floor((tokens * 100) / fits)} percent` : `${shortCount(tokens)}. How much fits is not known.`;
}

// For the panel of an agent.
const usedTexts = { contextWords, usedWords, costWords, MONEY_NOTE, sub: (tokens) => (tokens && allTokens(tokens) ? usedWords({ models: { all: tokens }, turns: 1 }).slice(0, -1) : '') };

const used = { of: null, at: 0, found: null, failure: null, loading: false };
async function loadUsed() {
  const of = here.turn;
  if (used.loading || !isOnline() || (used.of === of && now() - used.at < MINUTE)) return;
  Object.assign(used, { loading: true, at: now(), ...(used.of !== of && { found: null }), of });
  try {
    Object.assign(used, { found: await call('asks/limits', { ask: 'used' }), failure: null });
  } catch (failure) {
    used.failure = failure;
  }
  used.loading = false;
  draw();
}

const usedRow = (name, one, context = null) => h('div', { key: name, class: 'lines', 'data-item': '' }, h('p', { class: 'medium wrapped' }, name), h('p', { class: 'small' }, usedWords(one)),
  context && h('p', { class: 'small' }, `Context: ${contextWords(context)}`), one.cost && h('p', { class: 'small soft' }, costWords(one)));

function usedFailed() {
  return used.failure && h('div', { key: 'failure', role: 'alert', class: 'lines' }, failureLines(used.failure), line(button('Try again', () => {
    used.at = 0;
    loadUsed();
  })));
}

// On the page of the room.
function usedPart() {
  loadUsed();
  const { found } = used;
  if (!found || used.of !== here.turn) return usedFailed() || note('Asking your machines');
  const group = (title, rows) => rows.length > 0 && section(title, title, null, block({ class: 'rows' }, rows));
  return [
    usedFailed(),
    block({ key: 'room' }, usedRow('This room', found.room), found.room.since > 0 && note(`Counted since ${exact(found.room.since)}.`)),
    group('Agents', [...found.agents.map(({ agent, used: one, context }) => usedRow(at(agent), one, context)), found.gone.turns > 0 && usedRow('Agents that left', found.gone)].filter(Boolean)),
    group('Projects', found.projects.map(([key, one]) => usedRow(oneLine(key, 40), one))),
    group('Tasks', found.tasks.map(([key, one]) => usedRow(oneLine(key, 40), one))),
    found.missing.length > 0 && note(`The numbers of ${found.missing.map((name) => clean(name)).join(', ')} are missing.`),
    note(USED_SOURCE), note(found.room.cost ? MONEY_NOTE : NO_MONEY),
  ];
}

// On the page of an agent.
function agentUsed(who) {
  const { machine } = agentAt(who);
  if (machine.is_foreign) return null;
  loadUsed();
  const found = used.of === here.turn && used.found;
  const one = found && found.agents.find(({ agent }) => at(agent) === who);
  const spent = one ? one.used : {};
  const waits = found ? null : used.failure ? 'Not known now.' : 'Asking its machine';
  return section('Usage', 'Usage', null, block({ key: 'used' },
    setting('Context', waits || contextWords(one && one.context)), setting('Tokens', waits || usedWords(spent)),
    setting('Cost', waits || `${costWords(spent)}${spent.cost ? ` ${MONEY_NOTE}` : ''}`), note(USED_SOURCE)));
}
