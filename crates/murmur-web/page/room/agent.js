// Everything about one agent beside its work: what it does and in which project,
// what it is busy with, where it runs, and who reaches it.

const ROLES = ['worker', 'reviewer'];
const REACHES = {
  auto: 'Other agents reach it at once, without asking you.', inbox: 'Other agents reach it on its next turn, without asking you.',
  ask: 'murmur asks you before a message reaches it.', block: 'No agent reaches it.',
};

// What counts for messages between the agents of this Human, and why. What is set
// for the agent itself comes before what is set for the room.
function reachOf(machine, agent) {
  const [policy, source] = reach(machine, agent);
  const why = { agent: 'Set for this agent.', room: 'Set for the room.', machine: `Set for ${machine.name}.`, default: 'Nothing is set, and murmur then asks you.' };
  return [policy, why[source]];
}

// The task that an agent has now: what it works on, or what it reviews.
const taskOf = (who) => openTasks().find(({ state: how, worker, reviewer }) => (how === 'in_work' && worker && at(worker) === who) || (how === 'review' && reviewer && at(reviewer) === who));

// The projects of Plane, read each time an agent is opened, and the last refusal.
const offered = { of: null, list: null, failure: null, refusal: null };

async function loadProjects(of) {
  Object.assign(offered, { of, list: null, failure: null, refusal: null });
  let found;
  try {
    found = { list: (await call('asks/plane', { ask: 'projects' })).projects.filter(({ writes }) => writes) };
  } catch (failure) {
    // It is asked for again once the PIN was typed.
    if (failure.code === LOCKED) {
      state.unlocked = false;
      found = { of: null };
    } else found = { failure };
  }
  if (offered.of === of) Object.assign(offered, found);
  draw();
}

function aboutView(who) {
  const found = agentAt(who);
  if (!found) return empty('ROBOT', 'This agent is not enabled now', 'It appears here again once it is back.');
  const { machine, agent } = found;
  const running = subagentsOf(machine, agent.name);
  const part = (title, ...kids) => section(title, title, null, block(null, ...kids));
  const facts = (...all) => h('dl', { class: 'facts' }, all.filter(Boolean).map(([name, text]) => h('div', { key: name, class: 'value' }, h('dt', { class: 'value-name soft' }, name), h('dd', { class: 'grow text' }, text))));
  const ended = Object.keys((factsOf(machine) || {}).ended_subagents || {}).includes(agent.name);
  const subagents = (running.length > 0 || ended) && setting('Subagents', running.length ? subagentSummary(running) : 'None work now. Some ended a short time ago.', button('Show', () => {
    work.tab = 'subagents';
    draw();
  }, { 'aria-label': `Show the subagents of ${who}` }));
  // What it does now comes first, then what it is for, then what is set for it.
  return column('about', WIDEST,
    part('Now', facts(['Doing', oneLine(agent.activity, 200) || 'Nothing to report'], ['Since', lasting(agentLook(machine, agent).word, agent.since)]), !machine.is_foreign && taskLineOf(who), subagents),
    !machine.is_foreign && part('What it does', rolesOf(who), projectOf(who)),
    part('How it works', textOf(who, machine)),
    latePart(driveScript, 'gauges', who),
    latePart(driveScript, 'tunePart', who),
    !machine.is_foreign && latePart(limitsScript, 'agentUsed', who),
    !machine.is_foreign && latePart(limitsScript, 'agentLimits', who),
    part('Where it runs', facts(['Machine', `${machine.name}, ${machine.online ? 'online' : 'offline'}`], agent.folder && ['Folder', oneLine(agent.folder, 200)]), latePart(agentScript, 'runsPart', who) || (!agentScript.made && !agentScript.failure && !machine.is_foreign && machine.online && ghost('runs', '', setting('Claude', 'It runs', button('Stop', () => {}))))),
    part('Who reaches it', machine.is_foreign ? note(`Only ${otherOf(machine)} decides about it.`) : reachedBy(machine, agent)));
}

const textOf = (who, machine) => setting('Its text', machine.is_foreign ? `Read what ${otherOf(machine)} shows, or propose a change.` : 'What only this agent has to know, and all that it reads at its start.',
  [button('Open the text', () => openText({ agent: address(who) }), { key: 'open', 'aria-label': `Open the text for ${who}` }), !machine.is_foreign && button('What it reads', () => openText({ agent: address(who) }, 'counts'), { key: 'reads' })]);

function rolesOf(who) {
  const { roles = [] } = workOf(who) || {};
  return setting('Roles', 'What it does with the tasks of its project.', roleChoice(`role-${who}`, who, ROLES, roles, (role, isOn) => setRoles(who, ROLES.filter((one) => (one === role ? isOn : roles.includes(one))))));
}

function projectOf(who) {
  if (isLead(who)) return setting('Project', 'The lead covers all projects, so it needs none.');
  if (!plane()) return setting('Project', 'Plane is not connected, so there are no projects.', button('Connect Plane', () => openView('Plane')));
  if (isLocked()) {
    const { project } = workOf(who) || {};
    return setting('Project', 'Your PIN shows the projects of Plane.', [project && word(project, 'medium'), button('Unlock', toggleLock, { icon: 'LOCK_OPEN', blocked: guest() })]);
  }
  const of = `${here.turn} ${who}`;
  if (offered.of !== of && isOnline()) loadProjects(of);
  const { list, failure, refusal } = offered;
  const { project: now = null } = workOf(who) || {};
  const known = roomNow().projects.find(({ key }) => key === now);
  const reason = failure ? `The projects are not known: ${clean(failure.message)}` : list ? null : 'Asking Plane for the projects';
  const options = [[null, 'No project', 'It then gets no tasks.'], ...(list || []).map(({ key, name }) => [key, key, oneLine(name, 80)])];
  return [
    setting('Project', reason || (known ? oneLine(known.name, 80) : 'It gets tasks from its project, and from no other.'),
      menuButton('agent-project', `Project of ${who}: ${now || 'No project'}`, now || 'No project', options, now, (key) => { if (key !== now) chooseProject(who, now, list.find((one) => one.key === key)); }, guest() || reason)),
    refusal && h('div', { key: 'refusal', class: 'lines', role: 'alert' }, failureLines(refusal)),
  ];
}

// Without its last agent the room does not reach a project any more.
function chooseProject(who, now, chosen) {
  offered.refusal = null;
  const open = openTasks().filter(({ project }) => project === now).length;
  const isLast = now && inGroup(groupOfKey(now)).length === 1;
  propose({ change: 'work', agent: address(who), project: chosen ? { id: chosen.id, key: chosen.key, review: chosen.review || null } : null }, {
    warn: isLast && open > 0 && `It is the last agent of ${now}. ${plural(open, 'open task stays', 'open tasks stay')} in Plane, and no agent here works on ${open === 1 ? 'it' : 'them'} any more.`,
    refuse: (failure) => {
      offered.refusal = failure;
      draw();
    },
  });
}

function taskLineOf(who) {
  const task = taskOf(who);
  return task ? setting('Task', `${task.key} ${plainLine(task.title, 100)} · ${taskState(task.state)[1]}`, button('Open', () => openTask(task.key), { 'aria-label': `Open the task ${task.key}` })) : setting('Task', 'None now');
}

function reachedBy(machine, agent) {
  const [policy, why] = reachOf(machine, agent);
  const isOwn = agent.policy.source === 'agent';
  return [
    h('div', { key: 'reach', class: 'line top' }, icon(look('policy', policy).icon, 18), h('div', { class: 'lines grow' }, h('p', { class: 'medium' }, REACHES[policy]), note(why))),
    setting('Its own setting', 'Counts before what is set for the room and the machine.', [policyWaiting(machine, agent.name),
      policyButton(machine, agent.name, isOwn ? agent.policy.policy : null, isOwn ? look('policy', agent.policy.policy).word : 'Inherit')]),
    latePart(limitsScript, 'timedLines', { agent: { agent: agent.name, machine: machine.name } }),
  ];
}
