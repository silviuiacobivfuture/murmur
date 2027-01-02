// What agents propose that do not lead. The lead answers, or the Human in its place.

Object.assign(CARD_TEXTS, {
  judge: [() => 'The proposal still waits', ({ said }) => said],
});
const judge = ({ key }, verdict, said, note = '', task = null) => act({
  kind: 'judge', path: 'asks/task', said, judged: key,
  body: { ask: 'act', from: 'user', act: { act: 'judge', proposal: key, verdict, note, ...(task && { task }) }, sure: true },
});

function proposalLine(one) {
  const { key, by, about, project, title, text, at: since } = one;
  const isOpen = board.proposal === key;
  const isGoing = isPending((action) => action.kind === 'judge' && action.judged === key);
  const reason = blocked() || (isGoing ? 'Your answer is on its way' : null);
  // Without a note, one press answers. A refusal needs a note, and the others can have one.
  const open = () => {
    Object.assign(board, { proposal: isOpen ? null : key, note: '' });
    draw();
  };
  const note = isOpen ? (board.note || '').trim() : '';
  const answer = async (verdict, said, task = null) => {
    if (await judge(one, verdict, said, note, task) && board.proposal === key) board.proposal = null;
    draw();
  };
  // Those that are open, except the one whose text it wants to change.
  const others = openTasks().filter((task) => task.key !== about).map((task) => [task.key, task.key, plainLine(task.title, 80)]);
  const join = () => menuButton(`join-${key}`, 'Join it with a task that is there', 'Join', others, null,
    (task) => answer('joined', `Joined with ${task}`, task), reason || (others.length ? null : 'There is no open task'));
  return h('div', { key: `proposal ${key}`, class: 'lines proposal' },
    h('p', { class: 'line wraps' }, icon('CHAT_TEXT', 18, 'agent'), h('span', { class: 'medium' }, plainLine(title, 100))),
    h('p', { class: 'line wraps small soft' }, by ? agentName(at(by), { kind: 'small soft' }) : 'An agent that left',
      faint([about ? `another text for ${about}` : 'a new task', project, when(since), 'waits for the lead'].filter(Boolean).join(' · '))),
    h('p', { class: 'text' }, clean(text)),
    isOpen && longField(`proposal-${key}`, 'Note for the agent', board.note, (value) => { board.note = value; }, 'A refusal needs it. With the others you can leave it empty.', false),
    h('div', { class: 'line wraps' },
      button(about ? 'Change the task' : 'Add it as a task', () => answer(about ? 'changed' : 'added', about ? 'Changed' : 'Added the task'), { icon: 'CHECK', look: 'primary', blocked: reason }),
      isOpen ? button('Refuse it', () => answer('refused', 'Refused the proposal'), { icon: 'X', blocked: reason || (note ? null : 'Write the note first') })
        : [button('Refuse', open, { blocked: reason }), button('Add a note', open, { blocked: reason })],
      join(), isOpen && button('Not now', open)));
}

function proposalsSection(project) {
  const all = (state.status.proposals || []).filter((one) => !one.answer && (!project || !one.project || one.project === project));
  if (!all.length) return null;
  return section('proposals', `Proposed by agents (${all.length})`, null,
    note('These are no tasks yet. The lead answers each of them. You can also do it.'),
    block({}, all.map(proposalLine)));
}

// As `words` of `ProposalAnswer` in murmur-proto.
function answerWords({ verdict, task }) {
  if (verdict === 'added') return task ? `is a task now: ${task}` : 'is a task now';
  if (verdict === 'changed') return task ? `is in ${task} now` : 'is in the task now';
  if (verdict === 'joined') return `was joined with ${task || 'another one'}`;
  return 'was refused';
}

// Those that have an answer, above the tasks that are over.
function answeredSection(project) {
  const all = ((board.closed || {}).proposals || []).filter((one) => one.answer && (!project || !one.project || one.project === project));
  return all.length > 0 && section('answered', `Proposals with an answer (${all.length})`, null, block({}, all.map(({ key, by, title, answer }) => h('div', { key: `answered ${key}`, class: 'lines proposal' },
    h('p', { class: 'medium' }, plainLine(title, 100)),
    note([by ? at(by) : 'An agent that left', `It ${answerWords(answer)}`, when(answer.at)].join(' · ')),
    answer.note && h('p', { class: 'text' }, clean(answer.note))))));
}
