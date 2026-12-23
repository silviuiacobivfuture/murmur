// The first view: what needs the user, then what everything is doing.

// Messages still waiting for an answer from this phone.
const unanswered = (status) =>
  status.approvals.filter((item) => !pending.has(`decide ${idOf(item.id)}`));

// Two sentences that answer "is everything all right?".
function headline(status) {
  const all = status.machines.flatMap((m) => m.agents.map((a) => condition(m, a)[0]));
  const working = all.filter((kind) => kind === 'working').length;
  const waiting = unanswered(status).length;
  const down = status.machines.filter((machine) => !machine.online).length;
  const kids = [];
  if (waiting) {
    kids.push(h('strong', { class: 'needs' }, `${spelled(waiting)} message${waiting === 1 ? '' : 's'}`),
      waiting === 1 ? ' needs your answer. ' : ' need your answer. ');
  }
  if (working) kids.push(h('strong', null, `${spelled(working)} agent${working === 1 ? '' : 's'}`), ' working');
  else kids.push(h('strong', null, all.length ? 'All quiet' : 'No agents yet'));
  if (down) kids.push(', ', h('strong', null, `${spelled(down).toLowerCase()} machine${down === 1 ? '' : 's'}`), ' out of reach');
  kids.push('.');
  return h('h1', { key: 'headline' }, kids);
}

function nowView() {
  const { status } = state;
  if (!status.session) {
    return h('section', { key: 'none', class: 'empty' },
      h('h1', null, 'This computer is not in a session yet.'),
      h('p', null, 'Open murmur on the computer to create a session or join one. This page then shows its machines and agents.'));
  }
  const width = Math.min(document.getElementById('main').clientWidth || 340, 560);
  const troubles = [...state.problems, ...status.transfers.filter((t) => t.failed).map(failedTransfer)];
  const moving = status.transfers.filter((t) => !t.failed && t.done < t.total);
  const calm = [
    !status.approvals.length && 'waiting for you',
    !moving.length && 'being transferred',
    !troubles.length && 'going wrong',
  ].filter(Boolean);
  return h('div', { key: 'now', class: 'now' },
    h('div', { key: 'first', class: 'column' },
      flock(status, Math.round(width)),
      headline(status),
      approvals(status.approvals),
      problems(troubles),
      transfers(moving),
      calm.length > 0 && h('p', { key: 'calm', class: 'calm' },
        `Nothing is ${calm.length > 1 ? `${calm.slice(0, -1).join(', ')} or ${calm.at(-1)}` : calm[0]}.`)),
    h('div', { key: 'second', class: 'column' },
      status.machines.map(machineBlock),
      teams(status)));
}

// Buttons ignore taps just after the list changed, when a new message may have
// moved one under the user's thumb.
let approvalList = '';
let approvalsMoved = 0;
function approvals(items) {
  const sorted = [...items].sort((a, b) => a.timestamp.millis - b.timestamp.millis);
  const list = sorted.map((item) => idOf(item.id)).join();
  if (list !== approvalList) approvalsMoved = Date.now();
  approvalList = list;
  if (!items.length) return null;
  return h('section', { key: 'approvals', 'aria-label': 'Waiting for you' }, sorted.map(approval));
}

function approval(item) {
  const { message } = item.event;
  const key = `decide ${idOf(item.id)}`;
  const busy = state.busy.has(key);
  const machine = hex(message.machine);
  const answered = pending.get(key);
  const decide = (allow) => () => {
    if (Date.now() - approvalsMoved < 400) return;
    act(key, 'decide', { message: item.id, allow }, () => {
      expect(key, machine, allow, () => !state.status.approvals.some((other) => idOf(other.id) === idOf(item.id)));
      tell(`${allow ? 'Allowed.' : 'Rejected.'}${whenBack(machine)}`);
    });
  };
  return h('article', { key, class: 'approval' },
    h('h2', null, h('span', { class: 'to' }, 'To '), receiver(message),
      h('span', { class: 'from' }, `from ${author(item)}${message.team ? `, sent to @${message.team}` : ''}`)),
    longText(message.text, 'said'),
    files(message.attachments),
    message.hops >= 16 && h('p', { class: 'small' },
      `These agents have exchanged ${message.hops} messages without a person.`),
    h('p', { class: 'small' }, `Waiting ${since(item.timestamp.millis)}.`,
      !answered && whenBack(machine).replace('applies it', 'gets your answer')),
    failureBox(state.errors.get(key)),
    answered ? h('p', { class: 'answered' }, `${answered.value ? 'Allowed' : 'Rejected'}, not applied yet.${whenBack(machine)}`) : h('div', { class: 'pair' },
      h('button', { class: 'plain', disabled: busy, onclick: decide(false), 'aria-label': `Reject the message from ${author(item)}` }, 'Reject'),
      h('button', { class: 'main', disabled: busy, onclick: decide(true), 'aria-label': `Allow the message from ${author(item)}` }, busy ? 'Sending…' : 'Allow')));
}

// Shows the start of a long text, and all of it on request.
function longText(text, kind) {
  const long = text.length > 420 || text.split('\n').length > 9;
  if (!long) return h('p', { class: `text ${kind}` }, text);
  const start = text.split('\n').slice(0, 6).join('\n').slice(0, 320).trimEnd();
  return h('details', { class: 'long' },
    h('summary', null, h('span', { class: `text start ${kind}` }, `${start}…`), h('span', { class: 'more' }, 'Show all of it')),
    h('p', { class: `text ${kind}` }, text));
}

function files(attachments) {
  if (!attachments.length) return null;
  return h('ul', { class: 'files' }, attachments.map((file) =>
    h('li', null, h('a', { href: `/api/file/${hex(file.hash)}`, download: true },
      h('span', { class: 'file-name' }, file.name || 'unnamed file'), h('span', { class: 'small' }, size(file.size))))));
}

const failedTransfer = (transfer) => ({
  message: `${transferName(transfer)} did not arrive`,
  why: transfer.direction === 'sending' ? `Sending to ${transfer.machine} stopped.` : `Receiving from ${transfer.machine} stopped.`,
  fix: `It resumes when ${transfer.machine} is reachable.`,
  times: 1,
});

function problems(list) {
  if (!list.length) return null;
  const block = (problem, index) => h('li', { key: `${problem.code} ${problem.message} ${index}` }, failureBox(problem));
  return h('section', { key: 'problems', 'aria-labelledby': 'problems-title' },
    h('h2', { id: 'problems-title' }, 'Gone wrong'),
    h('ul', { class: 'bare' }, list.slice(0, 3).map(block)),
    list.length > 3 && h('details', { class: 'long' },
      h('summary', null, h('span', { class: 'more' }, `${list.length - 3} more`)),
      h('ul', { class: 'bare' }, list.slice(3).map(block))));
}

function failureBox(failure) {
  if (!failure) return null;
  const facts = [failure.at && ago(failure.at), failure.times > 1 && `${failure.times} times`].filter(Boolean);
  return h('div', { class: 'failure' },
    h('p', { class: 'what' }, sentence(failure.message)),
    h('p', null, sentence(failure.why)),
    h('p', { class: 'fix' }, h('b', null, 'To fix it: '), commands(failure.fix)),
    facts.length > 0 && h('p', { class: 'small' }, facts.join(', ')));
}

const sentence = (text) => {
  // Names of machines keep their spelling.
  const named = state.status && state.status.machines.some((m) => text.startsWith(`${m.name} `));
  const tidy = named ? text : text.charAt(0).toUpperCase() + text.slice(1);
  return /[.!?]$/.test(tidy) ? tidy : `${tidy}.`;
};

// Commands are written between backquotes.
const commands = (text) =>
  text.split('`').map((part, index) => (index % 2 ? h('code', null, part) : part));

const transferName = (transfer) =>
  transfer.name || { message: 'A message', clip: 'A clip', file: 'A file' }[transfer.what];

function transfers(list) {
  if (!list.length) return null;
  return h('section', { key: 'transfers', 'aria-labelledby': 'transfers-title' },
    h('h2', { id: 'transfers-title' }, 'On the move'),
    h('ul', { class: 'bare' }, list.map((transfer) => {
      const way = transfer.direction === 'sending' ? 'to' : 'from';
      const share = transfer.total ? Math.floor((100 * transfer.done) / transfer.total) : 0;
      return h('li', { key: `transfer ${transfer.id}`, class: 'transfer' },
        h('div', { class: 'line' }, h('span', { class: 'file-name' }, transferName(transfer)), h('span', { class: 'number' }, `${share}%`)),
        h('progress', { max: 100, value: share, 'aria-label': `${transferName(transfer)}, ${way} ${transfer.machine}` }),
        h('p', { class: 'small' }, `${way} ${transfer.machine}, ${size(transfer.done)} of ${size(transfer.total)}`));
    })));
}

function machineBlock(machine) {
  const facts = [
    machine.is_this && 'serves this page',
    !machine.online && 'unreachable',
    machine.queued > 0 && `${plural(machine.queued, 'message')} waiting for it`,
  ].filter(Boolean);
  return h('section', { key: `machine ${hex(machine.id)}`, class: `machine${machine.online ? '' : ' down'}` },
    h('h2', null, h('button', { class: 'row', onclick: () => openSheet('machine', { machine: hex(machine.id) }) },
      h('span', { class: 'name' }, machine.name),
      h('span', { class: 'small' }, facts.join(', ') || (machine.round_trip_micros ? `${Math.max(1, Math.round(machine.round_trip_micros / 1000))} ms away` : 'connected')))),
    machine.agents.length
      ? h('ul', { class: 'bare' }, machine.agents.map((agent) => agentRow(machine, agent)))
      : h('p', { class: 'small none' }, 'No agents. Enable one from inside Claude on this machine.'));
}

function agentRow(machine, agent) {
  const [kind, words] = condition(machine, agent);
  return h('li', { key: `agent ${agent.name}` },
    h('button', { class: `row agent ${kind}`, onclick: () => openSheet('agent', { machine: hex(machine.id), agent: agent.name }) },
      h('span', { class: 'line' },
        h('span', { class: 'name' }, mark(kind), h('span', { class: 'title' }, titleOf(agent))),
        h('span', { class: 'state' }, words)),
      titleOf(agent) !== agent.name && h('span', { class: 'address' }, `${agent.name}@${machine.name}`),
      pending.has(`dismiss ${hex(machine.id)} ${agent.name}`) && h('span', { class: 'address waits' }, `Being removed.${whenBack(hex(machine.id))}`),
      agent.activity && h('span', { class: 'activity' }, agent.activity)));
}

// A different shape for each state, so that colour is never needed.
const mark = (kind) => svg('svg', { class: `mark ${kind}`, viewBox: '0 0 12 12', 'aria-hidden': 'true' },
  kind === 'working' ? svg('path', { d: 'M2 1l9 5-9 5z' })
    : kind === 'idle' ? svg('circle', { cx: 6, cy: 6, r: 4 })
      : svg('path', { d: 'M2 2l8 8M10 2l-8 8' }));

function teams(status) {
  return h('section', { key: 'teams', class: 'machine', 'aria-labelledby': 'teams-title' },
    h('h2', { id: 'teams-title', class: 'row' }, 'Teams'),
    status.teams.length
      ? h('ul', { class: 'bare' }, status.teams.map((team) => h('li', { key: `team ${team.name}` },
        h('button', { class: 'row agent team', onclick: () => openSheet('team', { team: team.name }) },
          h('span', { class: 'line' }, h('span', { class: 'name' }, `@${team.name}`), h('span', { class: 'state' }, plural(team.members.length, 'agent'))),
          h('span', { class: 'activity' }, team.members.map((member) => member.agent).join(', '))))))
      : h('p', { class: 'small none' }, 'No teams. Open an agent to start one, then message all its members at once.'));
}
