// The page of one project: what waits for the Human, its goals, its stages in order,
// what does not go on, and how it goes. No number is about one agent.

function wayView(key) {
  const { failure, busy, found } = flowsNow();
  if (isLocked()) return lockedPart();
  const flow = flowOf(key);
  if (!flow) {
    if (failure) return failedView('The way of work was not loaded', failure, readAgain);
    return !found || busy ? waitFor('Loading the way of work') : empty('CHECKS', 'Nobody works in this project', 'Give an agent this project. Then you see here how its tasks go on.', button('Show the agents', () => openPart('agents'), { look: 'primary' }));
  }
  const isFree = flow.rules.preset === 'off';
  const isEmpty = !tasksOf(flow).length && !(flow.goals || []).length;
  return column(`way ${key}`, null,
    failure && h('div', { key: 'failure', class: 'notice bad' }, h('h2', { class: 'strong' }, 'This is what was read last'), failureLines(failure), line(button('Try again', readAgain))),
    isFree && freePart(key),
    !flow.people.length && h('div', { key: 'nobody', class: 'line wraps' }, icon('WARNING', 18, 'warn'), h('div', { class: 'grow' }, note('No agent works in this project now.')), button('Show the agents', () => openPart('agents'))),
    !isFree && paceLine(key), yoursPart(flow), goalsPart(flow),
    isEmpty ? h('div', { key: 'none', class: 'flow-none' }, empty('CHECK_SQUARE', 'No tasks yet', 'Write what you want to have. The lead gives it to an agent.', button('New task', () => openExtra('sheet', 'new', null), { look: 'primary', blocked: blocked() }))) : stagesPart(flow),
    stuckPart(flow), trendPart(flow), spentPart(flow), peoplePart(flow));
}

const freePart = (key) => h('div', { key: 'free', class: 'line wraps flow-free' }, icon('LOCK_OPEN', 20, 'plain'),
  h('div', { class: 'lines grow' }, h('h2', { class: 'strong' }, 'Agents work free here'), note('murmur checks nothing, reminds nobody and moves no task. You see the tasks as Plane has them.')),
  button('Choose the checks', () => showProject(key, 'checks')));

// The place of a task that waits for the Human.
function openWanted(what, key) {
  if (what === 'message' || what === 'answer') openView('Home');
  else openTask(key);
}

const MOST_YOURS = 3;
function yoursPart(flow) {
  const count = flow.for_you.length;
  if (!count) return null;
  const id = `${flow.project} yours`;
  const isOpen = openStages.has(id);
  const turn = () => {
    if (!openStages.delete(id)) openStages.add(id);
    draw();
  };
  return section('yours', `Your turn (${count})`, count > MOST_YOURS && button(isOpen ? 'Show fewer' : `Show ${count - MOST_YOURS} more`, turn), block({ class: 'rows' }, flow.for_you.slice(0, isOpen ? count : MOST_YOURS).map(({ key, what, since }, index) => {
    const [about, go] = WANTED[what] || ['It waits for you.', 'Look at it'];
    return h('div', { key: `yours ${key} ${what}`, class: 'line wraps flow-yours' }, icon('HAND_PALM', 20, 'warn'),
      h('div', { class: 'lines grow' }, h('p', { class: 'medium two-lines' }, nameOfTask(flow, key)), h('p', { class: 'small soft' }, `${key} · ${about} Since ${span(since)}.`)),
      button(go, () => openWanted(what, key), { look: index ? '' : 'primary', 'aria-label': `${go}: ${nameOfTask(flow, key)}` }));
  })));
}

function stuckPart(flow) {
  if (!flow.stuck.length) return null;
  return section('stuck', `Does not go on (${flow.stuck.length})`, null, block({ class: 'rows' }, flow.stuck.map((one) => {
    const [reason, help] = stuckWords(one);
    const title = nameOfTask(flow, one.key);
    return row({ key: `stuck ${one.key} ${one.why}`, height: null, bleed: true, leads: true, name: `${title}, ${reason}, for ${span(one.since)}` }, () => openTask(one.key),
      icon('WARNING', 20, 'bad'), h('span', { class: 'lines grow' }, h('span', { class: 'medium two-lines' }, title),
        h('span', { class: 'small' }, h('span', { class: 'bad medium' }, reason), h('span', { class: 'soft' }, `, for ${span(one.since)}. ${help}`))));
  })));
}

// Whoever works in it, and on what. By name, and never by how much they did.
function peoplePart(flow) {
  if (!flow.people.length) return null;
  const { lead } = flows.found;
  const doing = ({ doing: own, reviewing, away }) => (away ? 'Cannot be reached now' : [own.length && `Works on ${own.join(', ')}`, reviewing.length && `Reviews ${reviewing.join(', ')}`].filter(Boolean).join('. ') || 'Has no task now');
  return section('people', 'Who works here', button('Change', () => openPart('agents'), { 'aria-label': 'Change who works here' }), block({ class: 'rows' },
    lead && row({ key: 'lead', height: null, bleed: true, leads: true }, () => openAgent(at(lead)), icon('CROWN', 18), h('span', { class: 'lines grow' }, agentName(at(lead), { full: true }), h('span', { class: 'small soft' }, 'Leads. Writes the tasks and gives them out'))),
    flow.people.filter(({ agent }) => !lead || at(agent) !== at(lead)).map((one) => row({ key: at(one.agent), height: null, bleed: true, leads: true, drop: at(one.agent) }, () => openAgent(at(one.agent)),
      icon(one.away ? 'WIFI_SLASH' : 'ROBOT', 18, one.away ? 'plain' : 'agent'),
      h('span', { class: 'lines grow' }, agentName(at(one.agent), { full: true }), h('span', { class: 'small soft' }, `${one.roles.map((role) => ({ worker: 'Worker', reviewer: 'Reviewer' }[role] || role)).join(' and ') || 'No role yet'} · ${doing(one)}`))))));
}
