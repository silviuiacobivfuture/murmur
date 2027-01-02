// When agents write and when they test. The Human chooses the phase and the rule. The
// window has the same words in `pace.rs`.

const PHASES = { write: ['PENCIL_SIMPLE', 'Write', 'Agents write. While many work, nobody runs tests.'], test: ['CHECKS', 'Test', 'Agents test what is written, a few at a time. No new task begins.'] };
const PACE_RULE = { on: true, auto: true, writers: 5, quiet_above: 2, testers: 2, processor: 50 };
const paceOf = (key) => {
  const { phase = 'write', rule = PACE_RULE, writing = [], written = [], turns = [] } = (roomNow().paces || []).find(({ project }) => project === key) || {};
  return { phase, rule, writing, written, turns };
};

// As `ProjectPace::now` in murmur-proto.
function paceNow({ phase, rule, writing, written, turns }) {
  if (!rule.on) return 'Agents write and test as they like.';
  const rest = `${plural(written.length, 'task is', 'tasks are')} written and not tested.`;
  const many = plural(writing.length, 'agent writes', 'agents write');
  if (phase === 'test') return `${turns.length ? `It is the turn of ${turns.map(at).join(' and ')}` : 'Nobody tests now'}. ${rest}`;
  return writing.length > rule.quiet_above ? `${many}, so nobody runs tests. ${rest}` : `${many}, so agents may run tests. ${rest}`;
}

const setPace = (key, set, said) => act({ kind: 'level', key, said, path: 'asks/task', body: { ask: 'pace', project: key, set } });

// On the way of the project: the phase, and what goes on.
function paceLine(key) {
  const pace = paceOf(key);
  if (!pace.rule.on) return null;
  const [glyph, name] = PHASES[pace.phase];
  return h('div', { key: 'pace', class: 'line wraps' }, icon(glyph, 20, 'accent'), h('div', { class: 'lines grow' }, h('p', { class: 'medium' }, `Phase: ${name}`), h('p', { class: 'small soft' }, paceNow(pace))),
    button('Change', () => showProject(key, 'checks'), { 'aria-label': 'Change when agents write and test' }));
}

const switchOf = (id, name, about, isOn, reason, turn) => h('div', { key: id, class: 'check-line' },
  h('div', { class: 'lines grow' }, h('span', { id, class: 'medium' }, name), h('span', { class: 'small' }, about)),
  h('button', { type: 'button', class: `switch ${isOn ? 'on' : ''}`, role: 'switch', 'aria-checked': String(isOn), 'aria-labelledby': id, 'aria-disabled': reason ? 'true' : null, 'data-tip': reason, onclick: reason ? null : turn },
    h('span', { class: 'track-of' }, h('span', { class: 'knob' })), h('span', { class: 'small medium' }, isOn ? 'On' : 'Off')));

// Its name, the field, what it means, and the most.
const PACE_NUMBERS = [
  ['Write at once', 'writers', 'So many agents at most. The next task waits.', 1, 50],
  ['No tests above', 'quiet_above', 'While more agents than this write, nobody runs tests.', 0, 50],
  ['Test at once', 'testers', 'So many agents at most in the test phase.', 1, 50],
  ['Processor', 'processor', 'In percent, for all tests together. Your agents hear it.', 5, 100],
];

function pacePart(key, reason) {
  const pace = paceOf(key);
  const { rule, phase } = pace;
  loadPaces();
  return section('pace', 'When agents write and test', null,
    note('murmur tells your agents what they may do now. It cannot stop what they run.'),
    switchOf('pace-on', 'Phases', rule.on ? 'Agents write first. Then a few test what is written.' : 'Agents write and test as they like.', rule.on, reason, () => setPace(key, { on: !rule.on }, `Phases of ${key} are ${rule.on ? 'off' : 'on'}`)),
    rule.on && h('div', { key: 'phases', class: 'levels', role: 'radiogroup', 'aria-label': `Phase of ${key}` }, Object.entries(PHASES).map(([one, [glyph, name, about]]) => {
      const isNow = one === phase;
      return h('button', { key: one, type: 'button', id: `phase-${one}`, class: `row bleed level ${isNow ? 'chosen' : ''}`, role: 'radio', 'aria-checked': String(isNow), 'aria-disabled': reason ? 'true' : null, 'data-tip': reason,
        onclick: reason || isNow ? null : () => setPace(key, { phase: one }, `Phase of ${key}: ${name}`) },
      icon(glyph, 20, isNow ? 'accent' : 'plain'), h('span', { class: 'lines grow' }, h('span', { class: 'medium' }, isNow ? `${name}, now` : name), h('span', { class: 'small soft' }, isNow ? paceNow(pace) : about)));
    })),
    rule.on && switchOf('pace-auto', 'murmur changes the phase', rule.auto ? 'The test phase begins when everything in work is written.' : 'Only you change the phase.', rule.auto, reason, () => setPace(key, { auto: !rule.auto }, `${rule.auto ? 'You change' : 'murmur changes'} the phase of ${key}`)),
    rule.on && PACE_NUMBERS.map(([name, field_, help, least, most]) => valueRow(`pace-${key}-${field_}`, name, String(rule[field_]), {
      about: help, blocked: reason, save: (typed) => setPace(key, { [field_]: Number(typed) }, `${name} in ${key}: ${Number(typed)}`),
      check: (typed) => (/^\d{1,3}$/.test(typed) && Number(typed) >= least && Number(typed) <= most ? null : { what: `Write a number from ${least} to ${most}` }),
    })),
    paces.load !== null && note(`The processor of this machine was ${Math.floor(paces.load / 10)} percent busy in the last minute.`));
}

// How busy the machine is, which no other answer says. Once a minute while it is shown.
const paces = { at: 0, load: null };
async function loadPaces() {
  if (!isOnline() || isLocked() || now() - paces.at < MINUTE) return;
  paces.at = now();
  const found = await call('asks/task', { ask: 'pace', project: null }).catch(() => null);
  if (!found || found.load === undefined) return;
  paces.load = found.load;
  draw();
}
