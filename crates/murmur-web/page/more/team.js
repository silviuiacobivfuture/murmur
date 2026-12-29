// Creates a team or adds agents to one.

// `team` is null while creating one.
const teamEdit = (team, template = null) => ({ kind: 'team', view: teamView, team, template, name: template && !teamOf(`@${template}`) ? template : '', filter: '', chosen: [] });

function teamView(overlay) {
  const typed = overlay.name.trim().replace(/^@+/, '');
  const problem = overlay.team ? null : teamNameProblem(typed);
  const { chosen, template } = overlay;
  const reason = blocked() || problem || (chosen.length || template ? null : 'Choose at least one agent');
  const count = plural(chosen.length, 'agent', 'agents');
  const label = overlay.team
    ? (chosen.length ? `Add ${count}` : 'Add')
    : (chosen.length ? `Create with ${count}` : 'Create team');
  const submit = async () => {
    if (reason) return;
    state.overlay = null;
    const team = overlay.team || typed;
    if (template && !await act({ kind: 'begin', team, path: 'asks/team', body: { ask: 'from_template', from: 'user', team, template } })) return;
    // One after the other, so that they are listed in the order of choice.
    for (const agent of chosen) await act(teamChange(team, agent, true));
    if (!overlay.team && teamOf(`@${team}`)) openTeam(team);
    draw();
  };
  // Enter alone must not end a choice that has only begun.
  overlay.submit = (command) => { if (command) submit(); };
  return [
    overlayTitle(overlay.team ? `Add agents to @${overlay.team}` : 'New team'),
    !overlay.team && field('team-name', 'Team name, such as frontend', overlay.name, (value) => { overlay.name = value; }),
    !overlay.team && startFrom(overlay),
    problem && typed && h('p', { key: 'wrong', class: 'small warn', role: 'alert' }, problem),
    field('team-filter', 'Find agents', overlay.filter, (value) => { overlay.filter = value; }, { icon: 'MAGNIFYING_GLASS' }),
    candidates(overlay),
    aboutOthers(overlay),
    overlayButtons(button(label, submit, { look: 'primary', tip: `${COMMAND}+Enter`, blocked: reason })),
  ];
}

// The texts that a new team begins with, and whom it wants.
function startFrom(overlay) {
  const all = (state.templates || []).map(({ template }) => template);
  const chosen = all.find(({ name }) => name === overlay.template);
  const options = [[null, 'Nothing', 'You write what it is for later.'], ...all.map(({ name, about }) => [name, name, clean(about)])];
  return all.length > 0 && h('div', { key: 'start', class: 'lines' },
    setting('Start from', chosen ? clean(chosen.about) : 'A template brings purpose, rules and roles', menuButton('team-template', 'Start from', overlay.template || 'Nothing', options, overlay.template, (name) => { overlay.template = name; draw(); })),
    chosen && chosen.roles.length > 0 && note(`It wants ${chosen.roles.map(({ role, count }) => plural(count, role, `${role}s`)).join(' and ')}. You give the roles afterwards.`));
}

// What it means for other Humans, and why agents of theirs are missing.
function aboutOthers({ chosen }) {
  if (guest()) return note('The owner of this room decides about agents of others, and about teams that have some.');
  const ownersOf = (list) => [...new Set(list.map(otherOf).filter(Boolean))];
  const present = ownersOf(machines().filter((machine) => machine.agents.length));
  return h('div', { key: 'others' },
    ownersOf(chosen.map((agent) => agentAt(agent)).filter(Boolean).map(({ machine }) => machine)).map((human) =>
      note(`${human} sees everything that is written to this team, and approves what reaches their agents.`)),
    ownersOf(machines()).filter((human) => !present.includes(human)).map((human) =>
      note(`No agent of ${human} is in this room yet. ${theyJoin(human)}`)));
}

const teamChange = (team, agent, member) => ({
  kind: 'team', team, agent, member, path: 'team', body: { team, agent: address(agent), member },
});

function teamNameProblem(name) {
  if (!name) return 'Give the team a name';
  const wrong = nameHint('team', name);
  if (wrong) return wrong;
  return teamOf(`@${name}`) ? `@${name} exists already. Add agents to it instead` : null;
}

function candidates(overlay) {
  const team = overlay.team && teamOf(`@${overlay.team}`);
  const members = team ? team.members.map(at) : [];
  const ownerIn = (agent) => otherOf(agentAt(agent).machine);
  // Only the owner of a room adds agents of others to a team.
  const isGuest = Boolean(guest());
  const agents = allAgents().filter((agent) =>
    !members.includes(agent) && !(isGuest && ownerIn(agent)) && contains(overlay.filter, agent, titleOf(agent)));
  if (!agents.length) {
    return h('div', { key: 'none' }, note(overlay.filter.trim()
      ? 'No other agent has this name.'
      : 'Every agent is in this team already, or none has joined murmur yet.'));
  }
  return h('div', { key: 'candidates', class: 'scroll choices' }, agents.map((agent) => {
    const chosen = overlay.chosen.includes(agent);
    const about = `${agent}${ofHuman(ownerIn(agent))}`;
    const toggle = () => {
      overlay.chosen = chosen ? overlay.chosen.filter((other) => other !== agent) : [...overlay.chosen, agent];
      draw();
    };
    return row({
      key: agent, height: null, selected: chosen, name: `${titleOf(agent)}, ${about}`, 'aria-pressed': String(chosen),
    }, toggle,
    icon(chosen ? 'CHECK_SQUARE' : 'SQUARE', 18, chosen ? 'accent' : 'plain'),
    agentName(agent, { full: true }), faint(ofHuman(ownerIn(agent)).trim()));
  }));
}
