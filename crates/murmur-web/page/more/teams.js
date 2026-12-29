// Named groups of agents: all of them, and one page for each. What is only a
// text or a role changes at once. What lets more pass without the Human is shown
// first, see `propose`.

// As in murmur-proto: the most that fits, and each language in its own words.
const TEAM_TEXTS = [
  ['purpose', 'Purpose', 500, 'What is it for?', 'What this team is there for, in a few sentences. Each member reads it.'],
  ['done', 'Done means', 1000, 'When is something finished?', 'How a member knows that work is finished.'],
  ['rules', 'Rules', 4000, 'None', 'What every member keeps to. One on each line.'],
];
const LANGUAGES = [['ro', 'Română'], ['en', 'English'], ['de', 'Deutsch'], ['fr', 'Français'], ['es', 'Español'], ['it', 'Italiano']];
const ROLES = ['worker', 'reviewer'];

// Templates of the room, once they were read.
async function loadTemplates() {
  try {
    state.templates = (await call('asks/team', { ask: 'templates' })).templates;
  } catch {
    // An older daemon has none. A team can be made without.
    state.templates = [];
  }
  draw();
}

function teamsView() {
  const open = state.opened && teamOf(`@${state.opened}`);
  if (open) return teamPage(open);
  const all = teams();
  return [
    header('Teams', all.length ? plural(all.length, 'team', 'teams') : '',
      button('New team', () => openOverlay(teamEdit(null)), { icon: 'PLUS', look: 'primary', blocked: blocked(), bareIcon: isPhone() })),
    parts('Messages'),
    column('teams', null, all.length
      ? h('div', { class: 'teams' }, all.map(teamCard))
      : empty('USERS_THREE', 'No teams yet', 'A team is a few agents with one purpose. A message to @team reaches all of them. Start with a template, or with "New team".'),
    templatesPart()),
  ];
}

function teamCard(team) {
  const to = `@${team.name}`;
  const { purpose } = team.settings || {};
  const about = (purpose && oneLine(purpose.text, 200)) || 'No purpose yet';
  return row({ key: to, height: null, class: 'row card team-card', drop: to, name: `Open ${to}, ${plural(team.members.length, 'agent', 'agents')}`, 'data-item': '' }, () => openTeam(team.name),
    icon('USERS_THREE', 20), h('span', { class: 'lines grow' }, h('span', { class: 'line' }, word(to, 'heading'), faint(plural(team.members.length, 'agent', 'agents'))),
      h('span', { class: 'small soft two-lines' }, about), h('span', { class: 'small faint two-lines' }, team.members.map((member) => nameIn(at(member))).join(', '))));
}

function templatesPart() {
  const all = state.templates || [];
  return all.length > 0 && homePart('templates', 'Start from a template', null, card({ class: 'home-rows' }, all.map(({ template, built_in: isBuiltIn }) =>
    h('div', { key: template.name, class: 'line template' },
      row({ height: null, name: `New team from ${template.name}: ${template.about}` }, () => openOverlay(teamEdit(null, template.name)),
        icon('FILE', 18), h('span', { class: 'lines grow' }, word(template.name, 'medium'), h('span', { class: 'small soft' }, clean(template.about)))),
      !isBuiltIn && iconButton('TRASH', `Delete the template ${template.name}`, () => openOverlay(askChange({
        title: `Delete the template ${template.name}?`, yes: 'Delete', isDanger: true, rest: 'teams that began with it.',
        run: () => act({ kind: 'template', name: template.name, path: 'asks/team', body: { ask: 'delete_template', name: template.name } }).then(loadTemplates),
      })), { blocked: blocked() })))));
}

const patchTeam = (team, patch) => act({ kind: 'texts', team, path: 'asks/team', body: { ask: 'change', from: 'user', team, patch, why: '' } });

function teamPage(team) {
  const { name, settings } = team;
  const now = { members: [], projects: [], finisher: 'reviewer', language: 'en', ...settings };
  const to = `@${name}`;
  return [
    h('header', { class: 'line head' }, iconButton('ARROW_LEFT', 'Back', goBack), h('h1', { class: 'cut title grow' }, to),
      button('Message', () => openConversation(to), { icon: 'CHAT_TEXT', look: 'primary' }), teamMenu(team)),
    sections('team', to, [
      ['about', 'FILE', 'What it is for', () => card(null, TEAM_TEXTS.map((text) => teamText(name, now, text)),
        setting('Language', 'In which the members write', menuButton('team-language', `Language of ${to}`, new Map(LANGUAGES).get(now.language), LANGUAGES.map((one) => [...one, '']), now.language,
          (language) => patchTeam(name, { language }))))],
      ['members', 'USERS_THREE', 'Members', () => card(null,
        team.members.map((member) => [memberLine(team, now, at(member)), h('div', { key: `line ${at(member)}`, class: 'divider' })]),
        line(button('Add agents', () => openOverlay(teamEdit(name)), { icon: 'PLUS', blocked: blocked() })))],
      ['approvals', 'HAND_PALM', 'Approvals', () => card(null,
        setting('Between members', now.approval ? look('policy', now.approval).about : "Not set: each agent's own setting counts.",
          approvalButton('team-approval', `Approvals between members of ${to}`, now.approval, ['Not set', "Each agent's own setting counts."], { team: name })),
        note('This is only for messages between members. More freedom needs your PIN, and you see first what would pass.'))],
      ['tasks', 'CHECKS', 'Tasks', () => teamTasks(name, now)],
    ]),
  ];
}

const setting = (name, about, control) => h('div', { key: name, class: 'line wraps' }, h('div', { class: 'lines grow' }, word(name, 'medium'), h('span', { class: 'small soft' }, about)), control);

// Null is the first choice, with its name and meaning in `none`.
function approvalButton(id, label, current, none, of) {
  const options = [[null, ...none], ...['ask', 'auto', 'inbox', 'block'].map((policy) => [policy, look('policy', policy).word, look('policy', policy).about])];
  return menuButton(id, label, current ? look('policy', current).word : none[0], options, current || null, (policy) => {
    if (policy !== (current || null)) propose({ change: 'approval', of, policy });
  });
}

function teamText(team, now, [key, name, most, none, help]) {
  const { text = '', by, machine, at: time, before } = now[key] || {};
  const writer = { human: 'Written by you', somebody: `Changed on ${machine}` }[by] || (by && `Written by ${by.agent}@${machine}`);
  return valueRow(`team-${key}`, name, text, {
    isLong: true, none, help, blocked: blocked(), about: writer && `${writer}, ${when(time)}`,
    check: (typed) => (typed.length > most ? { what: `At most ${most} characters, not ${typed.length}` } : null),
    save: (typed) => patchTeam(team, { [key]: typed }),
    back: typeof before === 'string' && before !== text && { label: 'Put back', run: () => patchTeam(team, { [key]: before }) },
  });
}

function memberLine(team, now, member) {
  const found = agentAt(member);
  const { roles = [], approval, counts = true } = now.members.find((one) => at(one.agent) === member) || {};
  const mark = found ? agentLook(found.machine, found.agent) : { icon: 'WARNING', word: 'Not enabled now', tone: 'warn' };
  const whose = found && ofHuman(otherOf(found.machine));
  return h('div', { key: member, class: 'member lines', role: 'group', 'aria-label': member },
    h('div', { class: 'line' }, icon(mark.icon, 18, mark.tone), grow(agentName(member, { full: true }), whose && word(whose.trim(), 'small guest')),
      h('span', { class: `small ${mark.tone === 'warn' ? 'warn' : 'soft'}` }, mark.word),
      // The owner of the room decides about all of its teams.
      iconButton('TRASH', `Remove ${member} from this team`, () => removeMember(team, member), { blocked: blocked() || (found && guest() ? theirs(found.machine) : null) })),
    !counts && line(badge('CLOCK', 'Waits for your yes on Home', 'warn')),
    h('div', { class: 'line wraps' }, roleChoice(`role-${member}`, member, ROLES, roles, (role, isOn) => patchTeam(team.name, {
      roles: [{ agent: address(member), roles: ROLES.filter((one) => (one === role ? isOn : roles.includes(one))) }],
    })), approvalButton(`approval-${member}`, `Approvals for ${member} in this team`, approval, ['As the team', 'What is set for the whole team.'], { member: { team: team.name, agent: address(member) } })));
}

// Without Plane there is nothing to turn on.
function teamTasks(team, now) {
  const { plane } = state.status;
  if (!plane) return card(null, note('Tasks come from Plane, which is not connected. Once it is, this team can work on projects of yours.'),
    line(button('Connect Plane', () => openView('Plane'))));
  return card(null,
    setting('Work on tasks', now.tasks ? 'On: members take tasks from the projects below' : 'Off',
      button(now.tasks ? 'Turn off' : 'Turn on', () => propose({ change: 'tasks', team, on: !now.tasks }), { blocked: blocked() })),
    now.projects.map((project) => h('div', { key: project.id, class: 'line' }, grow(word(project.key, 'medium'), word(project.name), faint(`${project.open} open`)),
      iconButton('TRASH', `Take ${project.key} from this team`, () => propose({ change: 'project', team, project: project.id, key: project.key, on: false, review: null }), { blocked: blocked() }))),
    line(button('Add project', () => chooseProject(team, now), { id: 'add-project', icon: 'PLUS', blocked: blocked() })),
    now.tasks && [setting('Who finishes a task', now.finisher === 'human' ? 'Each one waits for you' : 'Done once a reviewer accepts it',
      menuButton('team-finisher', 'Who finishes a task', FINISHERS[now.finisher], [['reviewer', 'A reviewer', 'Done once a reviewer accepts it.'], ['human', 'You', 'Each finished task waits for you.']], now.finisher, (finisher) => propose({ change: 'finisher', team, finisher }))),
    setting('Tasks that others write', now.lead_begins ? 'The lead begins them' : 'You are asked before one begins',
      button(now.lead_begins ? 'Ask me first' : 'Let the lead begin', () => propose({ change: 'lead_begins', team, allowed: !now.lead_begins }), { blocked: blocked() }))]);
}

async function chooseProject(team, now) {
  try {
    const { projects } = await call('asks/plane', { ask: 'projects' });
    const free = projects.filter(({ id }) => !now.projects.some((one) => one.id === id));
    if (!free.length) addDone('No other project can be reached');
    else {
      toggleMenu({ id: 'add-project', label: 'Projects', current: null, options: free.map(({ id, key, name }) => [id, key, name]), choose: (id) => {
        const { key, review = null } = free.find((one) => one.id === id);
        propose({ change: 'project', team, project: id, key, on: true, review });
      } });
    }
  } catch (failure) {
    addProblem('The projects are not known', failure);
  }
  draw();
}

function teamMenu(team) {
  const { name } = team;
  const teamNames = teams().map((one) => one.name);
  return actionMenu('team-menu', `More for @${name}`, [
    { name: 'Rename', about: 'Messages and settings stay with it.', icon: 'PENCIL_SIMPLE', blocked: blocked(), run: () => openOverlay(nameEdit({
      title: `Rename @${name}`, what: 'team', now: name, taken: teamNames, help: (to) => `Agents then write to @${to}.`,
      save: (to) => patchTeam(name, { name: to }).then(() => { if (teamOf(`@${to}`)) state.opened = to; }),
    })) },
    { name: 'Save as a template', about: 'Its texts and roles, for another team.', icon: 'FILE', blocked: blocked(), run: () => openOverlay(nameEdit({
      title: 'Save as a template', what: 'template', now: null, label: 'Save', taken: (state.templates || []).map(({ template }) => template.name), help: () => 'No agent, project or approval is kept in it.',
      save: (to) => act({ kind: 'template', name: to, isNew: true, path: 'asks/team', body: { ask: 'save_template', from: { team: { team: name, name: to, about: `Like @${name}` } }, replace: false } }).then(loadTemplates),
    })) },
    { name: 'Delete', about: 'Its agents and messages stay.', icon: 'TRASH', blocked: blocked(), run: () => openOverlay(askChange({
      title: `Delete @${name}?`, yes: 'Delete the team', isDanger: true, rest: 'its agents, and the messages.', effects: { title: 'This is lost:', lines: ['Purpose, rules, roles and approvals of the team'] },
      run: () => patchTeam(name, { deleted: true }),
    })) },
  ]);
}

function removeMember(team, member) {
  const action = teamChange(team.name, member, false);
  // Before 0.4.0 a team is gone with its last member.
  if (team.members.length > 1 || team.settings) act(action);
  else {
    openOverlay(askFirst(`Remove the last agent of @${team.name}?`,
      'A team exists while it has members, so this also removes the team. Its messages stay in the history.',
      'Remove team', action));
  }
}

Object.assign(CARD_TEXTS, {
  texts: [({ team }) => `Team @${team} was not changed`, ({ team }) => `Changed @${team}`],
  template: [({ name }) => `The template ${name} is unchanged`, ({ name, isNew }) => (isNew ? `Saved the template ${name}` : `Deleted the template ${name}`)],
  begin: [({ team }) => `Team @${team} was not created`, ({ team }) => `Created @${team}`],
});
