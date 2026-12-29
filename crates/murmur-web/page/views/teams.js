// Named groups of agents.

function teamsView() {
  const all = teams();
  return [
    header('Teams', all.length ? plural(all.length, 'team', 'teams') : '',
      button('New team', () => openOverlay(teamEdit(null)), { icon: 'PLUS', look: 'primary', blocked: blocked(), bareIcon: isPhone() })),
    parts('Messages'),
    all.length
      ? column('teams', null, h('div', { class: 'teams' }, all.map(teamCard)))
      : empty('USERS_THREE', 'No teams yet',
        'A team is a name for several agents on any machines. A message to @team reaches all of them. Create one by choosing its first members.'),
  ];
}

function teamCard(team) {
  const to = `@${team.name}`;
  return card({ key: to, class: `team ${state.drag.target === to ? 'target' : ''}`, 'data-drop': to, 'aria-label': to },
    h('div', { class: 'line wraps' }, icon('USERS_THREE', 20),
      grow(heading(to), faint(plural(team.members.length, 'agent', 'agents'))),
      button('Message', () => openConversation(to), { icon: 'CHAT_TEXT' }),
      button('Add agents', () => openOverlay(teamEdit(team.name)), { icon: 'PLUS', blocked: blocked() })),
    team.members.map((member) => memberLine(team, at(member))));
}

function memberLine(team, member) {
  const found = agentAt(member);
  const whose = found ? ofHuman(otherOf(found.machine)) : '';
  // The owner of the room decides about all of its teams.
  const fixed = found && guest() ? theirs(found.machine) : null;
  const mark = found ? agentLook(found.machine, found.agent)
    : { icon: 'WARNING', word: 'Not enabled now', tone: 'warn' };
  return [
    h('div', { key: `line ${member}`, class: 'divider' }),
    h('div', { key: member, class: 'line member' }, icon(mark.icon, 18, mark.tone),
      grow(agentName(member, { full: true }), whose && word(whose.trim(), 'small guest')),
      h('span', { class: `small ${mark.tone === 'warn' ? 'warn' : 'soft'}` }, mark.word),
      iconButton('TRASH', `Remove ${member} from this team`, () => removeMember(team, member), { blocked: blocked() || fixed })),
  ];
}

function removeMember(team, member) {
  const action = teamChange(team.name, member, false);
  if (team.members.length > 1) act(action);
  else {
    openOverlay(askFirst(`Remove the last agent of @${team.name}?`,
      'A team exists while it has members, so this also removes the team. Its messages stay in the history.',
      'Remove team', action));
  }
}
