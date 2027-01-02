// How full the context of an agent is, and how much of the subscription is used. Both come
// with the state of the room, so they need no PIN. The words and levels are those of
// plan_use.rs in murmur-proto.

const PLAN_WINDOWS = [['five_hour', '5 hours', '5 h'], ['seven_day', '7 days', '7 d']];
const PLAN_NOTE = 'This is the use of your whole Claude account, and not only of this agent.';
const OLD_PLAN_NOTE = 'This is an old value. It changes with the next answer of Claude.';
const WINDOW_OVER = 'A new window began. Not known until the next answer of Claude.';
const NO_WINDOW = 'Claude said nothing about it with its last answer.';
const NEARLY = 80;
const OLD_PLAN = HOUR;
const NO_PLAN = {
  waits: ['not known yet', 'Not known until the next answer of Claude.'],
  no_plan: ['no plan', 'This agent uses an API key or a cloud provider, so it has no plan.'],
  nobody_in: ['no login', 'Nobody is logged in to Claude there. Type /login in its terminal.'],
  too_old: ['not told', 'The Claude of this agent does not tell murmur. Run `claude update` on that machine, then restart the agent.'],
  away: ['away', 'Its machine is away, and murmur knows no value from before.'],
};

// A colour, a sign and a word, so that nobody needs the colour.
const fillOf = (percent) => (percent >= 100 ? { tone: 'bad', glyph: 'WARNING_CIRCLE', word: 'full' } : percent >= NEARLY ? { tone: 'warn', glyph: 'WARNING', word: 'nearly full' } : { tone: '', glyph: null, word: '' });

const missingPlan = ({ kind, windows }) => (kind === 'nobody' ? 'nobody_in' : kind === 'key' || kind === 'cloud' ? 'no_plan' : windows.length ? null : 'waits');

// The newest value that any Claude of the same account said, or why there is none.
function planOf({ machine, agent }) {
  const { facts } = machine;
  if (!facts) return { none: 'away' };
  const plansOn = (one) => ((one.facts || {}).used || {}).plans || {};
  const own = plansOn(machine)[agent.name];
  if (!own) return { none: (facts.tunes || {})[agent.name] ? 'waits' : 'too_old' };
  const all = machines().filter((one) => !one.is_foreign).flatMap((one) => Object.values(plansOn(one)));
  const known = [own, ...all.filter(({ mark }) => mark && mark === own.mark)].filter(({ windows }) => windows.length);
  const plan = known.reduce((newest, one) => (one.at > newest.at ? one : newest), known[0] || own);
  const none = missingPlan(plan);
  return none ? { none } : plan;
}

// { percent, resets }, 'over', or nothing.
function windowOf(plan, kind) {
  const found = !plan.none && plan.windows.find((one) => one.kind === kind);
  if (!found) return null;
  return found.resets && found.resets <= now() ? 'over' : found;
}

const contextOf = ({ machine, agent }) => (((machine.facts || {}).used || {}).context || {})[agent.name] || null;
function contextPercent(context) {
  const { input = 0, output = 0, cache_read: read = 0, cache_write: write = 0 } = (context && context.tokens) || {};
  const tokens = input + output + read + write;
  return tokens && context.window ? Math.floor((tokens * 100) / context.window) : null;
}

// One bar. Without a number it is empty, and `text` says why.
function gauge(name, percent, text, full = name) {
  const { tone, glyph } = fillOf(percent || 0);
  return h('span', { key: name, class: `gauge ${tone}` },
    h('span', { class: 'line gauge-about' }, h('span', { class: 'soft' }, name), glyph && icon(glyph, 12), h('span', { class: 'cut' }, percent === null ? text : `${percent}%`)),
    progress((percent || 0) / 100, full));
}

// In the head of a chat and of an agent. One tap opens all of it.
function gauges(who) {
  const found = who && !isGroup(who) && agentAt(who);
  if (!found || found.machine.is_foreign) return null;
  const context = contextPercent(contextOf(found));
  const plan = planOf(found);
  const isOld = !plan.none && now() - plan.at >= OLD_PLAN;
  const windows = PLAN_WINDOWS.map(([kind, name, short]) => {
    const one = windowOf(plan, kind);
    const isKnown = one && one !== 'over';
    return { name, short, missing: one ? 'new' : 'not known', percent: isKnown ? one.percent : null, resets: isKnown && one.resets };
  });
  const said = ({ name, percent, resets }) => `${name}: ${percent === null ? 'not known' : `${percent} percent`}${fillOf(percent || 0).word && `, ${fillOf(percent).word}`}${resets ? `, begins again ${sinceWhen(resets)}` : ''}`;
  const all = [said({ name: 'Context', percent: context }), plan.none ? `Plan: ${NO_PLAN[plan.none][0]}` : `Plan of the account, ${windows.map(said).join(', ')}, from ${when(plan.at)}`];
  return h('button', {
    key: 'gauges', type: 'button', class: `gauges ${isOld ? 'is-old' : ''}`, onclick: () => openUsage(seatOf(who)),
    'aria-label': `Usage of ${nameIn(who)}. ${all.join('. ')}`, 'data-tip': `${all.join('.\n')}.`,
  }, gauge('Context', context, 'not known'),
  plan.none ? h('span', { key: 'none', class: 'gauge wide' }, h('span', { class: 'line gauge-about' }, h('span', { class: 'soft' }, 'Plan'), h('span', { class: 'cut' }, NO_PLAN[plan.none][0])), progress(0, 'Plan'))
    : windows.map(({ name, short, missing, percent }) => gauge(short, percent, missing, name)),
  isOld && h('span', { key: 'old', class: 'line soft small gauge-age' }, icon('CLOCK', 12), when(plan.at)));
}
