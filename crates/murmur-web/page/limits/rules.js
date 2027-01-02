// Approval settings that end by themselves, and the changes that only this script knows.

const RULE_ENDS = [['after', null, 'After a time'], ['at', null, 'At a time'], ['task', null, 'With a task']];
const UNITS = { m: 1, h: 60, d: 1440, w: 10080 };
const YEAR_MINUTES = 366 * 1440;

// As `read_length` and `length` in murmur-proto.
function readLength(typed) {
  const [, count, unit] = /^(\d{1,8})\s*([mhdw])$/.exec(typed.trim()) || [];
  const minutes = Number(count) * UNITS[unit];
  return minutes > 0 && minutes <= YEAR_MINUTES ? minutes : null;
}
function lengthWords(minutes) {
  if (minutes >= 1440 && minutes % 1440 === 0) return plural(minutes / 1440, 'day', 'days');
  return minutes >= 60 && minutes % 60 === 0 ? plural(minutes / 60, 'hour', 'hours') : plural(minutes, 'minute', 'minutes');
}
function endWords(ends) {
  if (ends.after) return `ends ${lengthWords(ends.after.minutes)} after your yes`;
  return ends.at ? `ends ${exact(ends.at.at)}` : `ends when ${oneLine(ends.task.key, 40)} is done`;
}

// The same sentences as `rule_words`.
function ruleWords({ of, policy }, room) {
  const whom = of === 'room' ? 'between the agents of the room' : of.agent ? `for ${nameIn(at(of.agent), room)}` : `for the agents on ${clean(of.machine)}`;
  return `Messages ${whom} ${{ auto: 'arrive at once, without a question to you', ask: 'wait for your yes', inbox: 'arrive with the next turn', block: 'are refused' }[policy]}.`;
}

const ruleId = (rule) => `rule ${idOf(rule.id)}`;
const seenRule = (rule, room) => sendLimit({ ask: 'seen', rule: rule.id }, { done: 'murmur says no more about this rule', failed: 'The rule was not put away' }, room && { room });

// It ends soon, or it ended.
function ruleCard({ rule, ended }, room = here.id) {
  const title = ended ? 'A rule ended' : 'A rule ends soon';
  const reason = blocked() || (isPending(({ kind, body }) => kind === 'limit-set' && body.ask === 'seen' && idOf(body.rule) === idOf(rule.id)) && 'It is being sent');
  const keep = () => inThisRoom(room, () => propose({ change: 'approval', of: rule.of, policy: rule.policy }));
  return h('section', { key: ruleId(rule), class: 'block', 'aria-label': title },
    cardTitle('CLOCK', 'warn', title, `It ${ended ? `ended ${exact(ended)}` : rule.at ? `ends ${exact(rule.at)}` : endWords(rule.ends)}`),
    h('p', { class: 'text' }, ruleWords(rule, room)),
    note(ended ? 'What was set before counts again.' : 'Then what was set before counts again.'),
    h('div', { class: 'line wraps' }, ended
      ? [button('OK', () => seenRule(rule, room), { icon: 'CHECK', look: 'primary', blocked: reason }), button('Set it again', () => inThisRoom(room, () => openTimed(rule.of, rule.policy)), { blocked: reason })]
      : [button('Let it end', () => seenRule(rule, room), { icon: 'CHECK', look: 'primary', blocked: reason }), button('Keep it', keep, { blocked: reason })]));
}

const noticeCard = ({ kind, notice }, room) => (kind === 'limit' ? limitCard(notice, room) : ruleCard(notice, room));

// Chooses a policy and its end.
function openTimed(of, policy = 'auto') {
  openOverlay({ kind: 'timed', isSheet: true, of, policy, way: 'after', after: '2h', at: '', task: null, view: timedView });
  wantFocus('timed-after');
}

function endOf({ way, after, at: moment, task }) {
  if (way === 'after') {
    const minutes = readLength(after);
    return minutes ? { ends: { after: { minutes } } } : { wrong: 'Write a time such as 90m, 2h or 3d' };
  }
  if (way === 'task') return task ? { ends: { task: { key: task } } } : { wrong: 'Choose a task first' };
  const time = new Date(moment).getTime();
  return time > now() && time - now() <= YEAR_MINUTES * MINUTE ? { ends: { at: { at: time } } } : { wrong: 'Choose a time that comes, in the next year' };
}

function timedView(sheet) {
  const { of, policy, way } = sheet;
  const { ends, wrong } = endOf(sheet);
  const reason = blocked() || wrong;
  const put = (more) => {
    Object.assign(sheet, more);
    draw();
  };
  sheet.submit = () => {
    if (reason) return;
    state.overlay = null;
    propose({ change: 'timed', of, policy, ends });
  };
  const policies = ['auto', 'inbox', 'ask', 'block'].map((one) => [one, look('policy', one).word, look('policy', one).about]);
  const said = wrong && { what: wrong, why: '' };
  return [
    overlayTitle('A rule that ends by itself'),
    h('p', { key: 'what' }, ruleWords({ of, policy })),
    setting('Messages', look('policy', policy).about, menuButton('timed-policy', `Messages: ${look('policy', policy).word}`, look('policy', policy).word, policies, policy, (one) => put({ policy: one }))),
    segmented('When it ends', RULE_ENDS, way, (one) => put({ way: one })),
    way === 'after' && checkedField('timed-after', 'It ends after', sheet.after, (value) => { sheet.after = value; }, { help: 'Such as 90m, 2h or 3d. It counts from your yes.', wrong: said }),
    way === 'at' && checkedField('timed-at', 'It ends at', sheet.at, (value) => { sheet.at = value; }, { type: 'datetime-local', help: 'In the time of this device.', wrong: said }),
    way === 'task' && setting('It ends with', 'When this task is done or cancelled.', menuButton('timed-task', `Task: ${sheet.task || 'none yet'}`, sheet.task || 'Choose a task', openTasks().map(({ key, title }) => [key, key, plainLine(title, 80)]), sheet.task, (task) => put({ task }), openTasks().length ? null : 'There is no open task')),
    note('Then what was set before counts again. murmur tells you before the end.'),
    overlayButtons(button('Go on', sheet.submit, { id: 'timed-set', look: 'primary', blocked: reason })),
  ];
}

// Below an approval setting: what ends by itself there, and the way to set one.
function timedLines(of) {
  const rules = (roomNow().timed || []).filter((rule) => sameOf(rule.of.machine ? 'machine' : rule.of, of));
  return [
    rules.map((rule) => h('p', { key: ruleId(rule), class: 'line small wrapped' }, icon('CLOCK', 14, 'warn'), h('span', null, `It ${rule.at ? `ends ${exact(rule.at)}` : endWords(rule.ends)}. Then what was set before counts again.`))),
    line(button('Set for a time', () => openTimed(of), { icon: 'CLOCK', small: true, blocked: blocked() || guest(), 'aria-label': `Set a rule that ends by itself for ${placeWords(of)}` })),
  ];
}

// When agents write and test in a project.
function paceFacts({ key, phase, rule }, { paces = [] }) {
  const what = `When agents write and test in ${oneLine(key, 20)}`;
  const word_ = { write: 'Write', test: 'Test' };
  const pace = paces.find(({ project }) => project === key);
  if (phase) return { what, before: pace && word_[pace.phase], after: word_[phase], means: 'murmur tells your agents. It cannot stop what they run.' };
  const said = ({ on, auto, writers, quiet_above: quiet, testers, processor }) => (on ? `Write at once: ${writers}. No tests above: ${quiet}. Test at once: ${testers}. Processor: ${processor} percent. ${auto ? 'murmur changes the phase.' : 'You change the phase.'}` : 'Agents write and test as they like.');
  return { what, before: pace && said(pace.rule), after: said(rule), means: 'murmur tells your agents. It cannot stop what they run.' };
}

// What a change of these kinds is about, see `changeFacts`.
function laterFacts(change, room) {
  const means = 'murmur tells you before the end. Then what was set before counts again.';
  switch (change.change) {
    case 'pace': return paceFacts(change, room === here.id ? roomNow() : {});
    case 'timed': {
      const facts = approvalFacts(change, room === here.id);
      return { ...facts, after: `${facts.after}, ${endWords(change.ends)}`, means };
    }
    case 'first_level': return { what: 'How murmur checks new projects', after: oneLine(change.level.preset || 'own', 20), means: 'It counts for projects that come into the room from now on.' };
    case 'start_model': return { what: 'Model of new agents', after: oneLine([change.tune.model, change.tune.effort].filter(Boolean).join(', '), 80), means: 'Agents that run now keep their model.' };
    case 'limit': return { what: `Limits for ${placeWords(change.of)}`, after: limitLines(change.limits).join('. ') || 'Nothing is limited.', means: LIMIT_NOTE };
    default: return { what: 'Something this page does not know', after: 'Reload the page' };
  }
}
