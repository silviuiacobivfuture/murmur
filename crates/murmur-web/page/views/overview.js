// Machines and what their agents are doing.

const COLUMN = 420;
const ALONE = 'Only one machine is in the room. To add another, install murmur there and run `murmur setup`. It finds this room and asks for its password.';

const newMessage = (bareIcon = false) => button('New message', () => openOverlay(finder('write')), {
  icon: 'CHAT_TEXT', bareIcon, tip: bareIcon ? 'New message (Alt+N)' : 'Alt+N',
});

function overviewView() {
  const agents = machines().flatMap((machine) => machine.agents.map((agent) => ({ machine, agent })));
  const count = (tone) => agents.filter(({ machine, agent }) => agentLook(machine, agent).tone === tone).length;
  const about = [plural(agents.length, 'agent', 'agents'), `${count('agent')} working`, count('warn') && `${count('warn')} stopped`].filter(Boolean).join(', ');
  const { projects } = roomNow();
  const isByProject = projects.length > 0 && prefs.agentsBy === 'project';
  const order = (by) => {
    prefs.agentsBy = by;
    savePrefs();
    draw();
  };
  const cards = isByProject ? projectCards(agents) : machines().map((machine) => [machineCard(machine), machine.agents.length]);
  return [
    header('Agents', about, button('New agent', startAgent, { icon: 'PLUS', look: 'primary', bareIcon: isNarrow(), blocked: blocked() })),
    column('overview', null,
      projects.length > 0 && segmented('Agents by', [['machine', null, 'By machine'], ['project', null, 'By project']], isByProject ? 'project' : 'machine', order),
      pasteCard(), inColumns(cards), !agents.length && firstAgent(), agents.length > 0 && machines().length === 1 && note(ALONE)),
  ];
}

const firstAgent = () => h('div', { key: 'first', class: 'lines first-agent' }, note('An agent is a Claude that works in a folder of one of your machines. Start the first one from here, or from your phone.'));

// The agents of each project, and those without one at the end.
function projectCards(agents) {
  const whose = ({ machine, agent }) => (workOf(`${agent.name}@${machine.name}`) || {}).project || null;
  const starting = machines().flatMap((machine) => startsOf(machine).now.length > 0 && latePart(agentScript, 'startRows', machine)).filter(Boolean);
  return [...roomNow().projects.map(({ key, name }) => [key, name]), [null, '']].map(([key, name]) => {
    const its = agents.filter((one) => whose(one) === key);
    if (!its.length && (key || !starting.length)) return null;
    return [block({ key: `project ${key}`, class: 'machine', 'aria-label': key || 'No project' },
      line(icon(key ? 'STACK' : 'ROBOT', 20), grow(heading(key || 'No project'), name && faint(oneLine(name, 80)))),
      !key && starting, its.map(({ machine, agent }) => agentPart(machine, agent))), its.length];
  }).filter(Boolean);
}

// Fills the columns evenly: each card, with its number of rows, goes to the shortest one.
function inColumns(cards) {
  const count = Math.min(Math.max(Math.floor((viewWidth() + 32) / (COLUMN + 32)), 1), 3);
  const columns = Array.from({ length: count }, () => ({ height: 0, cards: [] }));
  for (const [card, rows] of cards) {
    const shortest = columns.reduce((best, other) => (other.height < best.height ? other : best));
    shortest.cards.push(card);
    // Rows have a fixed height, so this is as good as measuring.
    shortest.height += 100 + (rows ? 85 * rows : 60);
  }
  return h('div', { class: 'columns' }, columns.map((one) => h('div', null, one.cards)));
}

function machineCard(machine) {
  return block({ key: hex(machine.id), class: 'machine', 'aria-label': machine.name },
    line(icon(machine.is_this ? 'DESKTOP' : 'LAPTOP', 20),
      grow(heading(machine.name, machine.name)),
      humanBadge(machine),
      !machine.online && badge('WIFI_SLASH', 'Offline', 'plain')),
    h('p', { class: 'faint cut facts' }, machineFacts(machine)),
    startsOf(machine).now.length > 0 && latePart(agentScript, 'startRows', machine),
    machine.agents.length
      ? machine.agents.map((agent) => agentPart(machine, agent))
      : note(joiningHint(machine)));
}

function machineFacts(machine) {
  const facts = [];
  if (machine.is_this) facts.push('Serves this page');
  else if (!machine.online) facts.push('Reconnects by itself');
  else if (machine.round_trip_micros !== null) facts.push(`Latency ${latency(machine.round_trip_micros)}`);
  if (machine.queued) facts.push(`${plural(machine.queued, 'message', 'messages')} queued for it`);
  return facts.join(' · ') || 'Latency not measured yet';
}

// Where an agent works and what it does there.
function placeOf(to, agent) {
  const { roles = [], project } = workOf(to) || {};
  const folder = oneLine(agent.folder, 200);
  return [folder && `Folder: ${folder}`, roles.length && `Roles: ${roles.join(', ')}`, project && `Project: ${project}`].filter(Boolean);
}

function agentPart(machine, agent) {
  const to = `${agent.name}@${machine.name}`;
  const running = subagentsOf(machine, agent.name);
  const sign = [to, machine.online, otherOf(machine), JSON.stringify(agent), span(agent.since), placeOf(to, agent),
    running.map(({ kind, since }) => `${kind} ${span(since)}`), isLead(to), state.drag.target === to].join('|');
  return part('button', to, sign, () => agentRow(machine, agent, running));
}

function agentRow(machine, agent, running) {
  const to = `${agent.name}@${machine.name}`;
  const title = titleOfAgent(agent);
  const whose = ofHuman(otherOf(machine));
  const mark = agentLook(machine, agent);
  const [counts, source] = reach(machine, agent);
  const policy = look('policy', counts);
  const activity = oneLine(agent.activity, 200) || (agent.status === 'working' ? 'Working' : 'Nothing to report');
  const tip = [
    activity,
    ...running.map((one) => `Subagent: ${oneLine(one.kind, 40)} for ${span(one.since)}`),
    ...placeOf(to, agent),
    'Press Enter or click to open it',
  ].filter(Boolean).join('\n');
  return row({ key: to, height: running.length ? 98 : 80, bleed: true, name: `${title}, ${to}${whose}, ${mark.word}${isLead(to) ? ', lead' : ''}`, tip, drop: to },
    () => openAgent(to),
    icon(mark.icon, 18, mark.tone, mark.word),
    h('span', { class: 'lines grow' },
      word(title, 'medium'), word(`${to}${whose}`, 'small soft'),
      h('span', { class: 'line doing' },
        h('span', { class: `small medium ${agent.status === 'working' && machine.online ? 'agent' : 'soft'}` }, lasting(mark.word, agent.since)),
        word(`· ${activity}`, 'small faint')),
      running.length > 0 && word(`Subagents: ${subagentSummary(running)}`, 'small agent')),
    isLead(to) && leadBadge(),
    badge(policy.icon, policy.word, policy.tone, `${policy.about} This is ${SOURCES[source]}.`));
}
