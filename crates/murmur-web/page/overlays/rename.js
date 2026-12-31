// Gives something another name, with the rules for names while it is typed.

// `about` has a title, what it is (see `checkName`), its name now, the names
// that are taken, help (gets the new name) and save, and optionally leads, label,
// is (whether it is still there) and more ({ label, run }), another way out.
const nameEdit = (about) => ({ kind: 'rename', name: about.now || '', taken: [], ...about });

function renameView(overlay) {
  const { title, what, now, taken, leads, label = 'Rename', help, save, is = () => true, more } = overlay;
  if (!is()) return null;
  const { code, says, free, name } = checkName(what, overlay.name, { taken, now, leads });
  const reason = blocked() || says || null;
  const finish = (then) => () => {
    state.overlay = null;
    draw();
    then(name);
  };
  overlay.submit = () => { if (!reason) finish(save)(); };
  return [
    overlayTitle(title),
    checkedField('new-name', what === 'template' ? 'Name' : 'New name', overlay.name, (value) => { overlay.name = value; },
      { wrong: code && !['name.same', 'name.empty'].includes(code) ? { what: says, instead: free } : null, help: help(name || overlay.name.trim() || 'NAME') }),
    more && line(button(more.label, finish(more.run), { look: 'bare', small: true, icon: 'ARROW_BEND_UP_LEFT', blocked: blocked() })),
    overlayButtons(button(label, overlay.submit, { look: 'primary', blocked: reason })),
  ];
}

const rename = (machine) => nameEdit({
  title: `Rename ${machine.name}`, what: 'machine', now: machine.name, is: () => machineById(hex(machine.id)),
  taken: machines().map(({ name }) => name), help: (name) => `Its agents become agent@${name}`,
  save: (name) => act({ kind: 'rename', from: machine.name, to: name, path: 'machine', body: { machine: machine.name, name } }),
});

function renameAgent(machine, agent) {
  const to = `${agent}@${machine.name}`;
  const save = (name) => act({
    kind: 'rename', from: to, to: name || "its Claude's name", late: !machine.online && machine.name, path: 'asks/arrange',
    body: { ask: 'rename_agent', agent: { agent, machine: machine.name }, name },
  });
  return nameEdit({
    title: `Rename ${to}`, what: 'agent', now: agent, leads: isLead(to), is: () => agentAt(to),
    taken: machine.agents.map(({ name }) => name), save,
    help: (name) => `Others then write to ${name}@${machine.name}. Conversation, roles and settings stay.${machine.online ? '' : ` It is renamed when ${machine.name} is back.`}`,
    more: { label: "Use the Claude's name", run: () => save(null) },
  });
}

// What can be done with an agent or a group besides writing to it.
function talkMenu(who) {
  const found = !isGroup(who) && agentAt(who);
  const facts = found && factsOf(found.machine);
  const withMachines = (name) => () => withScript(machinesScript, (made) => openOverlay(made[name](found.machine, found.agent.name)));
  return actionMenu('talk-menu', `More for ${who}`, [
    found && {
      name: 'Rename', about: 'Its conversation, roles and settings stay.', icon: 'PENCIL_SIMPLE',
      blocked: blocked() || theirs(found.machine), run: () => openOverlay(renameAgent(found.machine, found.agent.name)),
    },
    found && {
      name: 'Move to a room', about: 'You see first what changes.', icon: 'STACK', run: () => withScript(mapScript, ({ openMove }) => openMove(who)),
      blocked: blocked() || theirs(found.machine) || (rooms().length < 2 ? 'This machine is in no other room' : null),
    },
    // For agents that were started with `murmur claude`.
    facts && facts.restartable.includes(found.agent.name) && {
      name: 'Restart', about: 'Its Claude continues the conversation.', icon: 'ARROWS_CLOCKWISE', blocked: blocked(), run: withMachines('restartAgent'),
    },
    ...startEntries(found),
    sorted.byName.has(who) && {
      name: 'Remove conversation', about: 'It comes back with a new message.', icon: 'TRASH', blocked: blocked(), run: () => removeTalk(who),
    },
    found && {
      name: 'Remove from the room', about: 'Its Claude keeps running and can join again.', icon: 'TRASH', run: withMachines('dismissAgent'),
      blocked: blocked() || theirs(found.machine) || (isLeaving(hex(found.machine.id), found.agent.name) ? 'murmur removes it when its machine is back' : null),
    },
  ].filter(Boolean));
}

// For agents that ended, and for those that murmur started.
function startEntries(found) {
  if (!found || found.machine.is_foreign || !found.machine.online || !factsOf(found.machine)?.starts) return [];
  const { machine, agent } = found;
  const known = startsOf(machine).agents.find((one) => one.agent === agent.name);
  const entry = (name, about, icon, does) => ({ name, about, icon, blocked: blocked(), run: () => withScript(agentScript, (made) => made[does](`${agent.name}@${machine.name}`)) });
  if (agent.status === 'offline') return [entry('Start again', 'In its folder, with its old conversation.', 'ARROWS_CLOCKWISE', 'startAgain')];
  if (!known) return [];
  return [!known.window && entry('Show its window', `It opens on ${machine.name}.`, 'DESKTOP', 'showWindow'), entry('Stop', 'Its conversation stays.', 'X', 'stopAgent')];
}

async function removeTalk(who) {
  const send = (undo) => act({ kind: 'conversation', who, undo, path: 'asks/arrange', body: { ask: 'remove_conversation', with: who, undo } });
  if (!await send(false)) return;
  if (state.view === 'Work') goBack();
  if (talk.selected === who) talk.selected = null;
  offerUndo(`Removed the conversation with ${nameIn(who)}. Its messages stay until their time is over`, () => send(true), 'conversation-filter');
}

// Whether the Human took a conversation away, and nothing was written since.
function isTakenAway(who) {
  const removed = (state.status.removed_talks || []).find((one) => one.with === who);
  const last = (sorted.byName.get(who) || []).at(-1);
  return Boolean(removed) && !(last && earlier(removed.at, last.item.timestamp) < 0);
}

Object.assign(CARD_TEXTS, {
  conversation: [({ who }) => `The conversation with ${who} is unchanged`, ({ who, undo }) => `${undo ? 'Put back' : 'Removed'} the conversation with ${who}`],
});
