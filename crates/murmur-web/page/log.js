// The second view: what happened, newest first.

async function loadHistory(older) {
  const log = state.history;
  if (log.loading) {
    log.stale = true;
    return;
  }
  log.loading = true;
  log.stale = false;
  draw();
  try {
    const last = older && log.items.at(-1);
    const page = await call(`history?limit=60${last ? `&before=${last.timestamp.millis}.${last.timestamp.counter}` : ''}`);
    const known = new Set(log.items.map((item) => idOf(item.id)));
    const overlaps = page.some((item) => known.has(idOf(item.id)));
    // Without an overlap there may be a gap, so the older part starts again.
    const kept = older || overlaps ? log.items : [];
    if (older || !kept.length) log.more = page.length === 60;
    const all = new Map([...kept, ...page].map((item) => [idOf(item.id), item]));
    log.items = [...all.values()].sort((a, b) =>
      b.timestamp.millis - a.timestamp.millis || b.timestamp.counter - a.timestamp.counter);
    log.loaded = true;
    log.failure = null;
  } catch (failure) {
    log.failure = failure;
  }
  log.loading = false;
  draw();
  if (log.stale) setTimeout(loadHistory, 300);
}

function historyChanged() {
  if (state.tab === 'log') loadHistory();
  else state.history.stale = true;
}

function logView() {
  const log = state.history;
  const groups = [];
  for (const item of log.items) {
    const row = logRow(item);
    if (!row) continue;
    const name = day(item.timestamp.millis);
    if (!groups.length || groups.at(-1).name !== name) groups.push({ name, rows: [] });
    groups.at(-1).rows.push(row);
  }
  return h('div', { key: 'log', class: 'log' },
    h('h1', null, 'What happened'),
    failureBox(log.failure),
    !log.loaded && !log.failure && h('p', { class: 'opening' }, 'Loading…'),
    log.loaded && !groups.length && h('p', { class: 'none' },
      'Nothing yet. Messages between agents, shared clips and files are listed here.'),
    groups.map((group) => h('section', { key: group.name },
      h('h2', null, group.name), h('ol', { class: 'bare' }, group.rows))),
    log.loaded && log.more && h('button', { class: 'plain wide', disabled: log.loading, onclick: () => loadHistory(true) },
      log.loading ? 'Loading…' : 'Show older'));
}

const place = (content) => machineName(content.machine) || 'a removed machine';
const agentIn = (content) => `${content.agent}@${place(content)}`;

function messageName(id) {
  const found = state.history.items.find((item) => idOf(item.id) === idOf(id));
  return found && found.event.message
    ? ['a message from ', h('b', null, author(found)), ' to ', h('b', null, receiver(found.event.message))]
    : 'a message';
}

function logRow(item) {
  const [kind, content] = typeof item.event === 'string' ? [item.event, null] : Object.entries(item.event)[0];
  const describe = {
    message: () => [
      [h('b', null, author(item)), ' to ', h('b', null, target(content))],
      longText(content.text, 'said'), files(content.attachments),
      item.state && h('p', { class: `small ${item.state}` }, sentence(DELIVERY[item.state] || item.state)),
    ],
    answer: () => [[h('b', null, `${content.from}@${item.machine}`), ' answered you'], longText(content.text, 'said')],
    clip_text: () => [[h('b', null, item.machine), ' shared a clip'], longText(content, 'said')],
    clip_files: () => [[h('b', null, item.machine), ` shared ${plural(content.length, 'file')}`], files(content)],
    machine_joined: () => [[h('b', null, content.name), ' joined the session']],
    machine_removed: () => [[h('b', null, machineName(content.machine) || 'A machine'), ` was removed by ${item.machine}`]],
    machine_renamed: () => [[h('b', null, item.machine), ' renamed a machine to ', h('b', null, content.name)]],
    decision: () => [[h('b', null, item.machine), content.allow ? ' allowed ' : ' rejected ', messageName(content.message)]],
    policy_set: () => [[h('b', null, content.agent ? agentIn(content) : place(content)), ' set to ',
      h('b', null, content.policy ? POLICIES[content.policy][0].toLowerCase() : 'the standard choice'), `, from ${item.machine}`]],
    agent_dismissed: () => [[h('b', null, agentIn(content)), ` was removed from the swarm, from ${item.machine}`]],
    team_changed: () => [[h('b', null, agentIn(content)), content.member ? ' joined ' : ' left ', h('b', null, `@${content.team}`)]],
  }[kind];
  // Delivery steps are already shown on their message.
  if (!describe) return null;
  const [title, ...rest] = describe();
  return h('li', { key: idOf(item.id), class: 'entry' },
    h('time', { datetime: new Date(item.timestamp.millis).toISOString() }, clock(item.timestamp.millis)),
    h('div', null, h('p', { class: 'title' }, title), rest));
}
