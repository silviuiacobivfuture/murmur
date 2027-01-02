// What can be done with a chat. This is the only list of it: the button with three dots,
// a right click, the menu key and a long press all show the same.

function talkEntries(who) {
  const found = !isGroup(who) && agentAt(who);
  const facts = found && factsOf(found.machine);
  const withMachines = (name) => () => withScript(machinesScript, (made) => openOverlay(made[name](found.machine, found.agent.name)));
  return [
    { name: 'Open the chat', about: isGroup(who) ? 'The messages to all of them.' : 'Its messages.', icon: 'CHAT_TEXT', run: () => openConversation(who) },
    // What an agent does stays with its owner, so the same view has less.
    found && { ...(found.machine.is_foreign ? { name: 'See its messages with others', about: 'Only its owner sees its work.', icon: 'ARROWS_LEFT_RIGHT' }
      : { name: 'See its work', about: 'What it did, and what it does now.', icon: 'WRENCH' }), run: () => openAgent(who) },
    found && { name: 'Open its settings', about: 'Role, project, text, and who can write to it.', icon: 'GEAR', run: () => openAbout(who) },
    found && !found.machine.is_foreign && { name: 'Model and effort', about: 'Which model it uses, and how hard it thinks.', icon: 'LIGHTNING', blocked: blocked(), run: () => withScript(driveScript, ({ openTune, seatOf }) => openTune(seatOf(who))) },
    ...driveEntries(found && !found.machine.is_foreign && who),
    { name: 'Copy its address', about: isGroup(who) ? 'As you write it to an agent.' : 'As name@machine.', icon: 'COPY', run: () => copyText(who, `Copied ${who}`) },
    found && {
      name: 'Rename', about: 'Its chat, roles and settings stay.', icon: 'PENCIL_SIMPLE',
      blocked: blocked() || theirs(found.machine), run: () => openOverlay(renameAgent(found.machine, found.agent.name)),
    },
    found && {
      name: 'Move to a room', about: 'You see first what changes.', icon: 'STACK', run: () => withScript(mapScript, ({ openMove }) => openMove(who)),
      blocked: blocked() || theirs(found.machine) || (isLead(who) ? LEAD_STAYS : null),
    },
    // For agents that were started with `murmur claude`.
    facts && facts.restartable.includes(found.agent.name) && {
      name: 'Restart', about: 'Its Claude continues the conversation.', icon: 'ARROWS_CLOCKWISE', blocked: blocked() || theirs(found.machine), run: withMachines('restartAgent'),
    },
    ...startEntries(found),
    who !== EVERYBODY && sorted.byName.has(who) && {
      name: 'Hide chat', about: 'Only from this list. Nothing is deleted, and a new message shows it again.', icon: 'X', blocked: blocked(), run: () => removeTalk(who),
    },
    found && {
      name: 'Remove from the room', about: 'Its Claude keeps running and can join again.', icon: 'TRASH', run: withMachines('dismissAgent'),
      blocked: blocked() || theirs(found.machine) || (isLead(who) ? LEAD_STAYS : null) || (isLeaving(hex(found.machine.id), found.agent.name) ? 'murmur removes it when its machine is back' : null),
    },
  ].filter(Boolean);
}

// The same as the commands of these names in Claude Code.
const driveEntries = (who) => (who ? [
  ['Compact', 'A summary takes the place of its conversation (/compact).', 'ARROWS_DOWN_UP', 'compact'],
  ['New conversation', 'It forgets this one and keeps its name, tasks and notes (/clear).', 'PLUS', 'askFresh'],
  ['Usage', 'Its context, your plan and the cost (/usage).', 'COINS', 'openUsage'],
  ['Status', 'Its model, folder, account and MCP servers (/status).', 'CLIPBOARD_TEXT', 'openUsage', 'status'],
  ['MCP servers', 'What gives it more tools (/mcp).', 'WRENCH', 'openServers'],
  ['CLAUDE.md', 'The files that tell it how to work (/memory).', 'FILE', 'openMemory'],
  ['Skills', 'What it can do on a word of yours (/skills).', 'LIGHTNING', 'openSkills'],
].map(([name, about, icon, does, ...more]) => ({ name, about, icon, blocked: blocked(), run: () => withScript(driveScript, (made) => made[does](made.seatOf(who), ...more)) })) : []);

// For agents that ended, and for those that murmur started.
function startEntries(found) {
  if (!found || found.machine.is_foreign || !found.machine.online || !factsOf(found.machine)?.starts) return [];
  const { machine, agent } = found;
  const known = startsOf(machine).agents.find((one) => one.agent === agent.name);
  const entry = (name, about, icon, does, ...more) => ({ name, about, icon, blocked: blocked(), run: () => withScript(agentScript, (made) => made[does](`${agent.name}@${machine.name}`, ...more)) });
  if (agent.status === 'offline') return [entry('Start again', 'In its folder, with its old conversation.', 'ARROWS_CLOCKWISE', 'startAgain'), entry('Start in the background', 'Without a window. You can open it later.', 'ROBOT', 'startAgain', true)];
  if (!known) return [];
  return [!known.window && entry('Show its window', 'It opens on its machine.', 'DESKTOP', 'showWindow'), entry('Stop', 'Its conversation stays.', 'X', 'stopAgent')];
}

async function removeTalk(who) {
  const send = (undo) => act({ kind: 'conversation', who, undo, path: 'asks/arrange', body: { ask: 'remove_conversation', with: who, undo } });
  if (!await send(false)) return;
  if (state.view === 'Work') goBack();
  if (talk.selected === who) talk.selected = null;
  offerUndo(`The chat with ${nameIn(who)} is hidden. Nothing was deleted, and a new message shows it again`, () => send(true), 'conversation-filter');
}

function renameAgent(machine, agent) {
  const to = `${agent}@${machine.name}`;
  const save = (name) => act({
    kind: 'rename', from: to, to: name, late: !machine.online && machine.name, path: 'asks/arrange',
    body: { ask: 'rename_agent', agent: { agent, machine: machine.name }, name },
  });
  return nameEdit({
    title: `Rename ${to}`, what: 'agent', now: agent, leads: isLead(to), is: () => agentAt(to),
    taken: machine.agents.map(({ name }) => name), save,
    help: (name) => `Others then write to ${name}@${machine.name}. Its chat, roles and settings stay.${machine.online ? '' : ` It is renamed when ${machine.name} is back.`}`,
  });
}

Object.assign(CARD_TEXTS, {
  conversation: [({ who }) => `The chat with ${who} is unchanged`, ({ who, undo }) => (undo ? `Put back the chat with ${who}` : null)],
});
