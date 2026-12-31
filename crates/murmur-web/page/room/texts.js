// What the room is for, how much passes between its agents, and its tasks. Texts
// and roles change at once. What lets more pass without the Human is shown first,
// see `propose`.

// As in murmur-proto: the most that fits, and each language in its own words.
const ROOM_TEXTS = [
  ['purpose', 'Purpose', 500, 'What is it for?', 'What this room is there for, in a few sentences. Each agent reads it.'],
  ['done', 'Done means', 1000, 'When is something finished?', 'How an agent knows that work is finished.'],
];
const LANGUAGES = [['ro', 'Română'], ['en', 'English'], ['de', 'Deutsch'], ['fr', 'Français'], ['es', 'Español'], ['it', 'Italiano']];

// Those of the room and those that come with murmur, once they were read.
async function loadTemplates() {
  try {
    state.templates = (await call('asks/room', { ask: 'templates' })).templates;
  } catch {
    // A room works without any.
    state.templates = [];
  }
  draw();
}

const patchRoom = (patch, more = {}) => act({ kind: 'texts', path: 'asks/room', body: { ask: 'change', from: 'user', patch, why: '' }, ...more });
const setRoles = (who, roles) => patchRoom({ roles: [{ agent: address(who), roles }] }, { kind: 'roles', agent: who });

function textsPart() {
  const now = roomNow();
  return [
    block({ key: 'texts' }, ROOM_TEXTS.map((text) => roomText(now, text)), rulesRow(now),
      setting('Language', 'The agents write their tasks in it', menuButton('room-language', 'Language of the room', new Map(LANGUAGES).get(now.language), LANGUAGES.map((one) => [...one, '']), now.language,
        (language) => patchRoom({ language }), guest()))),
    templatesCard(now),
  ];
}

function roomText(now, [key, name, most, none, help]) {
  const { text = '', by, machine, at: time, before } = now[key] || {};
  const writer = { human: 'Written by you', somebody: `Changed on ${machine}` }[by] || (by && `Written by ${by.agent}@${machine}`);
  return valueRow(`room-${key}`, name, text, {
    isLong: true, none, help, blocked: fixedRoom(), about: writer && `${writer}, ${when(time)}`,
    check: (typed) => ([...typed].length > most ? { what: `At most ${most} characters, not ${[...typed].length}` } : null),
    save: (typed) => patchRoom({ [key]: typed }),
    back: typeof before === 'string' && before !== text && { label: 'Put back', run: () => patchRoom({ [key]: before }) },
  });
}

// It can be long, so it has an editor of its own, see `context/editor.js`.
function rulesRow({ rules }) {
  const { text = '' } = rules || {};
  const lines = clean(text).split('\n').filter((one) => one.trim());
  return h('div', { key: 'room-rules', class: 'value', role: 'group', 'aria-label': 'Rules' }, h('span', { class: 'value-name soft' }, 'Rules'),
    h('div', { class: 'grow lines' }, h('p', { class: text ? 'text' : 'faint' }, lines.slice(0, 4).join('\n') || 'None'), lines.length > 4 && faint(`${plural(lines.length - 4, 'more line', 'more lines')}`)),
    button('Open the text', () => openText('room'), { id: 'room-rules-open', small: true, 'aria-label': 'Open the text for this room' }));
}

function templatesCard(now) {
  const all = state.templates || [];
  return block({ key: 'templates' },
    setting('Template', 'Brings purpose, rules and roles. It replaces the texts above.', menuButton('room-template', 'Use a template', 'Use a template',
      all.map(({ template: { name, about } }) => [name, name, oneLine(about, 200)]), null, (name) => openOverlay(useTemplate(name, now)), guest() || (all.length ? null : 'There are no templates'))),
    all.filter(({ built_in: isBuiltIn }) => !isBuiltIn).map(({ template: { name } }) => h('div', { key: name, class: 'line' }, icon('FILE', 18), grow(word(name, 'medium'), faint('yours')),
      iconButton('TRASH', `Delete the template ${name}`, () => openOverlay(askChange({
        title: `Delete the template ${name}?`, yes: 'Delete', isDanger: true, rest: 'rooms that began with it.',
        run: () => act({ kind: 'template', name, path: 'asks/room', body: { ask: 'delete_template', name } }).then(loadTemplates),
      })), { blocked: blocked() }))));
}

function useTemplate(name, now) {
  const lost = [...ROOM_TEXTS, ['rules', 'Rules']].filter(([key]) => (now[key] || {}).text).map(([, title]) => title);
  return askChange({
    title: `Use the template ${name}?`, yes: 'Use it', rest: 'agents, projects and messages.', effects: lost.length > 0 && { title: 'This is replaced:', lines: lost },
    run: () => act({ kind: 'use', name, path: 'asks/room', body: { ask: 'use_template', from: 'user', template: name } }),
  });
}

const saveTemplate = () => nameEdit({
  title: 'Save as a template', what: 'template', now: null, label: 'Save', taken: (state.templates || []).map(({ template }) => template.name), help: () => 'No agent, project or approval is kept in it.',
  save: (name) => act({ kind: 'template', name, isNew: true, path: 'asks/room', body: { ask: 'save_template', from: { room: { name, about: `Like ${state.status.room}` } }, replace: false } }).then(loadTemplates),
});

function approvalLines() {
  const { approval, agents } = roomNow();
  const none = "Each agent's own setting counts.";
  const options = [[null, 'Not set', none], ...['ask', 'auto', 'inbox', 'block'].map((policy) => [policy, look('policy', policy).word, look('policy', policy).about])];
  const late = approval ? agents.filter(({ counts }) => !counts).map(({ agent }) => at(agent)) : [];
  return [
    stateLine('Approvals', null,
      menuButton('room-approval', `Approvals between the agents of this room: ${policyWord(approval, 'Not set')}`, policyWord(approval, 'Not set'), options, approval, (policy) => {
        if (policy !== approval) propose({ change: 'approval', of: 'room', policy });
      })),
    late.length > 0 && [word('It does not count yet for:', 'medium'),
      late.map((who) => h('div', { key: who, class: 'line wraps' }, grow(agentName(who, { full: true })), button('Include', () => propose({ change: 'include', agent: address(who) }), { blocked: blocked(), 'aria-label': `Include ${who}` }))),
      note('They came after you decided. Until you include them, their own setting counts.')]];
}

// Of those that do not go on, for each project.
const MAX_STUCK = 3;

function projectsPart() {
  const now = roomNow();
  if (!plane()) {
    return block(null, note('Tasks come from Plane, which is not connected. Once it is, your agents can work on projects of yours.'),
      line(button('Connect Plane', () => openView('Plane'))));
  }
  const reason = fixedRoom();
  const turn = now.tasks ? 'Turn off' : 'Turn on';
  return [
    block({ key: 'work' },
      setting('Work on tasks', now.tasks ? 'On: agents take tasks from their project' : 'Off', button(turn, () => propose({ change: 'room_tasks', on: !now.tasks }), { blocked: reason, 'aria-label': `${turn} tasks` })),
      now.tasks && [setting('Who finishes a task', now.finisher === 'human' ? 'Each one waits for you' : 'Done once a reviewer accepts it',
        menuButton('room-finisher', 'Who finishes a task', FINISHERS[now.finisher], [['reviewer', 'A reviewer', 'Done once a reviewer accepts it.'], ['human', 'You', 'Each finished task waits for you.']], now.finisher,
          (finisher) => { if (finisher !== now.finisher) propose({ change: 'room_finisher', finisher }); }, guest())),
      setting('Tasks that others write', now.lead_begins ? 'The lead begins them' : 'murmur asks you before one begins',
        button(now.lead_begins ? 'Ask me first' : 'Let the lead begin', () => propose({ change: 'room_lead_begins', allowed: !now.lead_begins }), { blocked: reason }))]),
    now.projects.map(projectCard),
    !now.projects.length && block({ key: 'none' }, note('No agent has a project yet. Open an agent and choose one.')),
  ];
}

function projectCard({ id, key, name, ...project }) {
  const open = openTasks().filter(({ project }) => project === key);
  const states = ['review', 'in_work', 'to_do', 'later'].map((how) => [taskState(how)[1], open.filter((task) => task.state === how).length]).filter(([, count]) => count);
  const stuck = open.filter((task) => ['yours', 'stuck'].includes(groupOf(task))).slice(0, MAX_STUCK);
  const { address: to, workspace } = plane();
  return block({ key: `project ${id}`, 'aria-label': `${key} · ${oneLine(name, 60)}` },
    h('div', { key: 'title', class: 'line wraps' }, grow(word(`${key} · ${oneLine(name, 60)}`, 'strong')), outside('Open in Plane', planePage(to, `${workspace}/projects/${id}/issues`))),
    note(`Agents: ${inGroup(groupOfKey(key)).map((who) => nameIn(who)).join(', ') || 'none'}`),
    note(states.map(([how, count]) => `${how} ${count}`).join(' · ') || 'No open tasks'),
    stuck.length > 0 && h('div', { key: 'stuck', class: 'rows stuck' }, stuck.map((task) => taskLine(task))),
    note(`Checks: ${levelName(project)}`),
    line(button('Way of work', () => showProject(key), { 'aria-label': `Show the way of work of ${key}` }), button('Checks', () => showProject(key, 'checks'), { 'aria-label': `Change the checks of ${key}` })));
}

Object.assign(CARD_TEXTS, {
  texts: [() => 'The room was not changed', () => 'Changed the room'],
  use: [() => 'The room was not changed', ({ name }) => `The room has the texts of ${name} now`],
  roles: [({ agent }) => `The roles of ${agent} are unchanged`, ({ agent }) => `Changed the roles of ${agent}`],
  template: [({ name }) => `The template ${name} is unchanged`, ({ name, isNew }) => (isNew ? `Saved the template ${name}` : `Deleted the template ${name}`)],
});
