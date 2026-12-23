// Details and secondary actions for one agent, team or machine. It opens over
// the page, and the phone's back gesture closes it.

let opened = 0;
// `about` holds a machine's ID and an agent's name, or a team's name. The sheet
// has its own identity, because machines and agents can be renamed while it is
// open and typed text must survive that.
function openSheet(kind, about) {
  opened += 1;
  state.sheet = { kind, ...about, id: `sheet-${opened}`, was: null, confirm: 0 };
  history.pushState({ sheet: state.sheet }, '');
  state.errors.clear();
  state.results.clear();
  draw();
}

// Agents have no lasting identity in the status, so a rename is recognised by
// one agent disappearing and one appearing in the same folder. If there is any
// doubt nothing is assumed, or a message could reach the wrong agent.
function followRename(before, after) {
  const { sheet } = state;
  if (!sheet || sheet.kind !== 'agent') return;
  const agentsIn = (status) =>
    (status.machines.find((machine) => hex(machine.id) === sheet.machine) || { agents: [] }).agents;
  const [old, next] = [agentsIn(before), agentsIn(after)];
  const agent = old.find((a) => a.name === sheet.agent);
  if (!agent || next.some((a) => a.name === sheet.agent)) return;
  const only = (list, others) => list.filter((a) =>
    a.folder === agent.folder && !others.some((b) => b.name === a.name));
  const gone = only(old, next);
  const come = only(next, old);
  if (gone.length !== 1 || come.length !== 1) return;
  sheet.was = sheet.agent;
  sheet.agent = come[0].name;
  sheet.confirm = 0;
  history.replaceState({ sheet }, '');
}

function drawSheet() {
  const dialog = document.getElementById('sheet');
  const body = document.getElementById('sheet-body');
  if (state.phase !== 'ready' || !state.sheet) {
    if (dialog.open) dialog.close();
    show(body);
    placeToast();
    return;
  }
  show(body, h('div', { key: state.sheet.id, class: 'inside' }, sheetContent(state.sheet)));
  if (!dialog.open) {
    dialog.showModal();
    dialog.scrollTop = 0;
    placeToast();
  }
}

function sheetContent(sheet) {
  if (sheet.kind === 'team') {
    const team = state.status.teams.find((t) => t.name === sheet.team);
    if (team) return teamSheet(team);
    return [sheetTop(`@${sheet.team}`), h('p', null, 'This team has no members left, so it is gone.')];
  }
  const machine = machineBy(sheet.machine);
  if (sheet.kind === 'machine') {
    if (machine) return machineSheet(machine, sheet);
    return [sheetTop('Machine'), h('p', null, 'It is no longer in the session.')];
  }
  const agent = agentBy(sheet.machine, sheet.agent);
  if (agent) return agentSheet(machine, agent, sheet);
  return [
    sheetTop(sheet.agent, machine && `on ${machine.name}`),
    h('p', { key: 'gone' }, 'No agent has this name any more. It was removed or renamed. Close this and choose it from the list.'),
    messageForm(sheet.agent, 'Your message', null, true),
  ];
}

const sheetTop = (title, small) => h('div', { class: 'sheet-top' },
  h('h2', { id: 'sheet-title' }, title, small && h('span', { class: 'address' }, small)),
  h('button', { class: 'plain close', onclick: () => history.back(), autofocus: true }, 'Close'));

function agentSheet(machine, agent, sheet) {
  const [kind, words] = condition(machine, agent);
  const address = { agent: agent.name, machine: machine.name };
  return [
    sheetTop(titleOf(agent), at(address)),
    sheet.was && h('p', { key: 'was', role: 'status' }, `Renamed: it was ${sheet.was} when you opened this.`),
    h('p', { class: `state ${kind}` }, mark(kind), words),
    agent.activity && h('p', { class: 'text' }, agent.activity),
    agent.folder && h('p', { class: 'small folder' }, agent.folder),
    messageForm(at(address), `Message ${titleOf(agent)}`,
      machine.online ? null : `${machine.name} is unreachable. The message waits until it is back.`),
    policyChoice(machine, agent),
    agentTeams(address),
    dismissal(machine, agent, address, sheet),
  ];
}

function machineSheet(machine, sheet) {
  return [
    sheetTop(machine.name),
    h('p', { class: `state ${machine.online ? 'idle' : 'away'}` }, mark(machine.online ? 'idle' : 'away'),
      machine.is_this ? 'This page comes from it' : machine.online ? 'connected' : 'unreachable'),
    machine.round_trip_micros !== null && machine.online && !machine.is_this
      && h('p', null, `A message takes about ${(machine.round_trip_micros / 1000).toFixed(1)} ms there and back.`),
    machine.queued > 0 && h('p', null, `${plural(machine.queued, 'message')} will be sent when it is back.`),
    !machine.online && h('p', null, 'It may be asleep, switched off or disconnected from the tailnet.'),
    policyChoice(machine, null),
    renameForm(machine, sheet),
  ];
}

// The choice for one agent, or for a whole machine when `agent` is null.
function policyChoice(machine, agent) {
  const id = hex(machine.id);
  const place = `policy ${id} ${agent ? agent.name : ''}`;
  // A machine's own choice is only visible through an agent that follows it.
  const read = () => {
    const from = agent ? agentBy(id, agent.name)
      : (machineBy(id)?.agents || []).find((a) => a.policy.source !== 'agent');
    if (!from) return undefined;
    return from.policy.source === (agent ? 'agent' : 'machine') ? from.policy.policy : null;
  };
  const waiting = pending.get(place);
  const chosen = waiting ? waiting.value : read();
  const scope = agent ? { agent: { agent: agent.name, machine: machine.name } } : { machine: machine.name };
  const choice = (policy, [label, detail]) => h('label', { key: `${policy}`, class: 'choice' },
    h('input', {
      type: 'radio', name: 'policy', checked: chosen === policy, disabled: state.busy.has('policy'),
      onchange: () => act('policy', 'policy', { scope, policy }, () => {
        expect(place, id, policy, () => read() === policy);
        tell(`Changed: ${label.toLowerCase()}.${whenBack(id)}`);
      }),
    }),
    h('span', null, label, h('span', { class: 'small' }, detail)));
  const inherits = agent && agent.policy.source !== 'agent';
  const standard = agent
    ? ['Same as its machine', inherits ? `Now: ${POLICIES[agent.policy.policy][0].toLowerCase()}.` : 'Follows the choice made for the machine.']
    : ['Standard', 'Ask me first.'];
  return h('section', { key: 'policy' },
    h('fieldset', null, h('legend', null, agent ? 'When another agent writes to it' : 'When a message arrives for its agents'),
      choice(null, standard), Object.entries(POLICIES).map(([policy, words]) => choice(policy, words))),
    waiting && h('p', { class: 'waits' }, `Not applied yet.${whenBack(id)}`),
    h('p', { class: 'small' }, agent ? 'Your own messages never need approval.'
      : `Agents with their own choice keep it.${chosen === undefined ? ' The current choice is not known, because no agent here follows it.' : ''}`),
    failureBox(state.errors.get('policy')));
}

function renameForm(machine) {
  const id = hex(machine.id);
  const rename = (event) => {
    event.preventDefault();
    const field = document.getElementById('machine-name');
    const name = toLabel(field.value);
    if (!name || name === machine.name) {
      field.focus();
      return;
    }
    act('rename', 'machine', { machine: machine.name, name }, () => {
      field.value = name;
      expect(`rename ${id}`, id, name, () => machineBy(id).name === name);
      tell(`${machine.name} is now called ${name}.`);
    });
  };
  const waiting = pending.get(`rename ${id}`);
  return h('section', { key: 'rename' },
    h('form', { onsubmit: rename },
      h('label', { for: 'machine-name' }, 'Name'),
      h('div', { class: 'pair' },
        h('input', { id: 'machine-name', type: 'text', value: machine.name, maxlength: 63, autocapitalize: 'none', autocomplete: 'off', spellcheck: 'false' }),
        h('button', { class: 'plain', disabled: state.busy.has('rename') }, 'Rename'))),
    waiting && h('p', { class: 'waits' }, `Changing to ${waiting.value}.`),
    failureBox(state.errors.get('rename')));
}

// Asks a second time, in place, because it cannot be undone from here.
function dismissal(machine, agent, address, sheet) {
  const id = hex(machine.id);
  const place = `dismiss ${id} ${agent.name}`;
  const confirm = (time) => () => {
    sheet.confirm = time;
    render();
    // The question replaces the button that had the focus, and may be off screen.
    const next = document.getElementById(time ? 'keep' : 'dismiss');
    if (next) next.focus();
  };
  const dismiss = () => {
    if (Date.now() - sheet.confirm < 400) return;
    act('dismiss', 'dismiss', { agent: address }, () => {
      expect(place, id, true, () => !agentBy(id, address.agent));
      tell(`${at(address)} is removed.${whenBack(id)}`);
      if (state.sheet === sheet) history.back();
    });
  };
  const body = pending.has(place) ? h('p', { class: 'waits' }, `It is being removed.${whenBack(id)}`)
    : sheet.confirm ? [
      h('p', null, h('b', null, `Remove ${at(address)}?`), ' Its Claude session keeps running, but no longer sends or receives messages. It can be enabled again from inside Claude.'),
      h('div', { class: 'pair' },
        h('button', { id: 'keep', class: 'plain', onclick: confirm(0) }, 'Keep it'),
        h('button', { class: 'main danger', disabled: state.busy.has('dismiss'), onclick: dismiss }, 'Remove it')),
    ] : h('button', { id: 'dismiss', class: 'plain wide', onclick: () => confirm(Date.now())() }, 'Remove from the swarm');
  return h('section', { key: 'dismiss' }, body, failureBox(state.errors.get('dismiss')));
}

function messageForm(to, label, note, gone) {
  const busy = state.busy.has('send');
  const send = (event) => {
    event.preventDefault();
    const field = document.getElementById('message-text');
    if (!field.value.trim()) {
      field.focus();
      return;
    }
    state.results.delete('send');
    act('send', 'send', { to, text: field.value, reply_to: null }, (sent) => {
      field.value = '';
      state.results.set('send', sent);
    });
  };
  return h('form', { key: 'message', onsubmit: send },
    h('label', { for: 'message-text' }, label),
    h('textarea', { id: 'message-text', rows: 3, enterkeyhint: 'enter' }),
    note && h('p', { class: 'small' }, note),
    failureBox(state.errors.get('send')),
    state.results.has('send') && h('ul', { class: 'bare results', role: 'status' }, state.results.get('send').map((one) =>
      h('li', { key: at(one.to) }, `${at(one.to)}: ${DELIVERY[one.state] || one.state}`))),
    h('button', { class: 'main wide', disabled: busy || gone }, busy ? 'Sending…' : 'Send message'));
}

const changeTeam = (team, address, member) =>
  act('team', 'team', { team, agent: address, member }, () =>
    tell(member ? `${at(address)} joined @${team}` : `${at(address)} left @${team}`));

const memberBox = (team, address, member) => h('input', {
  type: 'checkbox', disabled: state.busy.has('team'), checked: member,
  onchange: (event) => changeTeam(team, address, event.target.checked),
});

function agentTeams(address) {
  const create = (event) => {
    event.preventDefault();
    const field = document.getElementById('new-team');
    const team = toLabel(field.value);
    if (!team) {
      field.focus();
      return;
    }
    field.value = '';
    changeTeam(team, address, true);
  };
  const isIn = (team) => team.members.some((member) => at(member) === at(address));
  return h('section', { key: 'teams' },
    h('fieldset', null, h('legend', null, 'Teams'),
      state.status.teams.map((team) => h('label', { key: team.name, class: 'choice' },
        memberBox(team.name, address, isIn(team)), h('span', null, `@${team.name}`)))),
    h('form', { onsubmit: create },
      h('label', { for: 'new-team' }, 'New team'),
      h('div', { class: 'pair' },
        h('input', { id: 'new-team', type: 'text', maxlength: 63, autocapitalize: 'none', autocomplete: 'off', spellcheck: 'false' }),
        h('button', { class: 'plain', disabled: state.busy.has('team') }, 'Create'))),
    failureBox(state.errors.get('team')));
}

function teamSheet(team) {
  const members = new Map(team.members.map((address) => [at(address), { address, title: at(address) }]));
  const everyone = new Map(members);
  for (const machine of state.status.machines) {
    for (const agent of machine.agents) {
      const address = { agent: agent.name, machine: machine.name };
      everyone.set(at(address), { address, title: titleOf(agent) });
    }
  }
  const count = members.size;
  return [
    sheetTop(`@${team.name}`),
    messageForm(`@${team.name}`, `Message ${count === 1 ? 'its only member' : `all ${count} members`}`),
    h('section', { key: 'members' },
      h('fieldset', null, h('legend', null, 'Members'),
        [...everyone].map(([name, { address, title }]) => h('label', { key: name, class: 'choice' },
          memberBox(team.name, address, members.has(name)),
          h('span', null, title, title !== name && h('span', { class: 'small' }, name))))),
      h('p', { class: 'small' }, 'A team without members disappears.'),
      failureBox(state.errors.get('team'))),
  ];
}

// Names are lowercase letters, digits and hyphens.
const toLabel = (text) =>
  text.toLowerCase().replace(/[^a-z0-9]+/g, '-').slice(0, 63).replace(/^-+|-+$/g, '');
