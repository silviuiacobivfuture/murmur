// What agents propose that do not lead. The lead answers, or the Human in its place.

Object.assign(CARD_TEXTS, {
  judge: [() => 'The proposal still waits', ({ said }) => said],
});
const judge = ({ key }, verdict, said, note = '') => act({
  kind: 'judge', path: 'asks/task', said, judged: key,
  body: { ask: 'act', from: 'user', act: { act: 'judge', proposal: key, verdict, note }, sure: true },
});

function proposalLine(one) {
  const { key, by, about, project, title, text, at: since } = one;
  const isOpen = board.proposal === key;
  const isGoing = isPending((action) => action.kind === 'judge' && action.judged === key);
  const reason = blocked() || (isGoing ? 'Your answer is on its way' : null);
  const refuse = () => {
    Object.assign(board, { proposal: isOpen ? null : key, whyNot: '' });
    draw();
  };
  const send = async () => {
    if (await judge(one, 'refused', 'Refused the proposal', board.whyNot.trim()) && board.proposal === key) board.proposal = null;
    draw();
  };
  return h('div', { key: `proposal ${key}`, class: 'lines proposal' },
    h('p', { class: 'line wraps' }, icon('CHAT_TEXT', 18, 'agent'), h('span', { class: 'medium' }, plainLine(title, 100))),
    h('p', { class: 'line wraps small soft' }, by ? agentName(at(by), { kind: 'small soft' }) : 'An agent that left',
      faint([about ? `another text for ${about}` : 'a new task', project, when(since), 'waits for the lead'].filter(Boolean).join(' · '))),
    h('p', { class: 'text' }, clean(text)),
    isOpen && longField(`proposal-${key}`, 'Why not?', board.whyNot, (value) => { board.whyNot = value; }, 'The agent reads this.', false),
    h('div', { class: 'line wraps' },
      isOpen ? button('Refuse it', send, { icon: 'X', blocked: reason || ((board.whyNot || '').trim() ? null : 'Write it first') })
        : button(about ? 'Change the task' : 'Add it as a task', () => judge(one, about ? 'changed' : 'added', about ? 'Changed' : 'Added the task'), { icon: 'CHECK', look: 'primary', blocked: reason }),
      button(isOpen ? 'Not now' : 'Refuse', refuse, { blocked: isGoing ? reason : null })));
}

function proposalsSection(project) {
  const all = (state.status.proposals || []).filter((one) => !one.answer && (!project || !one.project || one.project === project));
  if (!all.length) return null;
  return section('proposals', `Proposed by agents (${all.length})`, null,
    note('These are no tasks yet. The lead answers each of them. You can also do it.'),
    block({}, all.map(proposalLine)));
}

