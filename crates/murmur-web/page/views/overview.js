// Machines and what their agents are doing.

const COLUMN = 420;
const ALONE = 'Only one machine is in the room. To add another, install murmur there and run `murmur setup`. It finds this room and asks for its password.';

const newMessage = (bareIcon = false) => button('New message', () => openOverlay(finder('write')), {
  icon: 'PLUS', look: 'primary', bareIcon, tip: bareIcon ? 'New message (Alt+N)' : 'Alt+N',
});

function overviewView() {
  const agents = machines().flatMap((machine) => machine.agents.map((agent) => ({ machine, agent })));
  const working = agents.filter(({ machine, agent }) => machine.online && agent.status === 'working').length;
  const about = `${plural(agents.length, 'agent', 'agents')} on ${plural(machines().length, 'machine', 'machines')}, ${working} working`;
  return [
    header('Agents', about, newMessage(isPhone())),
    plane() && parts('Agents'),
    column('overview', null, pasteCard(), machineColumns(), machines().length === 1 && note(ALONE)),
  ];
}

// Fills the columns evenly: each card goes to the shortest one.
function machineColumns() {
  const count = Math.min(Math.max(Math.floor((viewWidth() + 16) / (COLUMN + 16)), 1), 3);
  const columns = Array.from({ length: count }, () => ({ height: 0, cards: [] }));
  for (const machine of machines()) {
    const shortest = columns.reduce((best, other) => (other.height < best.height ? other : best));
    shortest.cards.push(machineCard(machine));
    // Rows have a fixed height, so this is as good as measuring.
    shortest.height += 100 + (machine.agents.length ? 85 * machine.agents.length : 60);
  }
  return h('div', { class: 'columns' }, columns.map(({ cards }) => h('div', null, cards)));
}

function machineCard(machine) {
  return card({ key: hex(machine.id), class: 'machine', 'aria-label': machine.name },
    line(icon(machine.is_this ? 'DESKTOP' : 'LAPTOP', 20),
      grow(heading(machine.name, machine.name)),
      humanBadge(machine),
      !machine.is_foreign && iconButton('PENCIL_SIMPLE', `Rename ${machine.name}`, () => openOverlay(rename(machine)), { tip: 'Rename this machine' }),
      machine.online
        ? badge('CHECK_CIRCLE', 'Online', 'good')
        : badge('WIFI_SLASH', 'Offline', 'plain')),
    h('p', { class: 'faint cut facts' }, machineFacts(machine)),
    machine.agents.length
      ? machine.agents.map((agent) => [h('div', { key: `line ${agent.name}`, class: 'divider' }), h('div', { key: agent.name, class: 'with-pencil' }, agentPart(machine, agent), agentPencil(machine, agent.name))])
      : [divider(), note(joiningHint(machine))]);
}

function machineFacts(machine) {
  const facts = [];
  if (machine.is_this) facts.push('Serves this page');
  else if (!machine.online) facts.push('Reconnects by itself');
  else if (machine.round_trip_micros !== null) facts.push(`Latency ${latency(machine.round_trip_micros)}`);
  if (machine.queued) facts.push(`${plural(machine.queued, 'message', 'messages')} queued for it`);
  return facts.join(' · ') || 'Latency not measured yet';
}

// Where an agent works and which teams it is in.
function placeOf(to, agent) {
  const inTeams = teams().filter((team) => team.members.some((member) => at(member) === to)).map((team) => `@${team.name}`);
  const folder = oneLine(agent.folder, 200);
  return [folder && `Folder: ${folder}`, inTeams.length && `Teams: ${inTeams.join(', ')}`].filter(Boolean);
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
  const policy = look('policy', agent.policy.policy);
  const activity = oneLine(agent.activity, 200) || (agent.status === 'working' ? 'Working' : 'Nothing to report');
  const tip = [
    activity,
    ...running.map((one) => `Subagent: ${oneLine(one.kind, 40)} for ${span(one.since)}`),
    ...placeOf(to, agent),
    'Press Enter or click to open it',
  ].filter(Boolean).join('\n');
  return row({ key: to, height: running.length ? 94 : 76, bleed: true, name: `${title}, ${to}${whose}, ${mark.word}${isLead(to) ? ', lead' : ''}`, tip, drop: to },
    () => openAgent(to),
    icon(mark.icon, 18, mark.tone, mark.word),
    h('span', { class: 'lines grow' },
      word(title, 'medium'), word(`${to}${whose}`, 'small soft'),
      h('span', { class: 'line doing' },
        h('span', { class: `small medium ${agent.status === 'working' && machine.online ? 'accent' : 'soft'}` }, lasting(mark.word, agent.since)),
        word(`· ${activity}`, 'small faint')),
      running.length > 0 && word(`Subagents: ${subagentSummary(running)}`, 'small agent')),
    isLead(to) && leadBadge(),
    badge(policy.icon, policy.word, policy.tone, `${policy.about} This is ${SOURCES[agent.policy.source]}.`));
}
