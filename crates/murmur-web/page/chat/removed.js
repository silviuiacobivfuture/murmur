// A chat with an agent that was removed from the room. It can be read, but nothing can be
// sent there, so a few words take the place of the field.

// Where the one before worked, if that is still there.
function machineNamed(who) {
  const { machine } = address(who);
  return machines().some(({ name }) => name === machine) ? { machine } : {};
}

function goneBlock(who) {
  const { text, files } = draftFor(who);
  const left = files.length > 0 && plural(files.length, 'file', 'files');
  return h('div', { key: 'gone', class: 'gone-block', role: 'note' },
    h('p', { class: 'medium' }, whyNobody(who)),
    !isGroup(who) && h('div', { key: 'next', class: 'line wraps' }, grow(h('p', { class: 'small soft' }, 'A new agent can go on with its work.')),
      button('Start a new agent', () => startAgent(machineNamed(who)), { icon: 'PLUS', small: true, blocked: blocked() })),
    (text.trim() || left) && h('div', { key: 'draft', class: 'line wraps' }, grow(h('p', { class: 'small soft' }, text.trim() ? `Not sent: ${oneLine(text, 120)}${left ? ` (${left})` : ''}` : `Not sent: ${left}`)),
      text.trim() && button('Copy the text', () => copyText(text, 'Copied the text'), { icon: 'COPY', small: true })));
}

// There is no field that could take what is pasted.
document.addEventListener('paste', () => {
  if (state.view === 'Messages' && !state.overlay && !isTyping()) cannotWrite(talk.selected);
});

const REMOVED_FIRST = { icon: 'PROHIBIT', word: 'Not delivered', tone: 'bad', about: 'The agent was removed before it got this.' };

// When an agent is removed, its machine first records that, and then ends each message that
// still waited. So the history tells these from messages that somebody denied.
const ended = { version: -1, keys: new Set() };
function wasRemovedFirst(key) {
  if (ended.version !== log.version) Object.assign(ended, { version: log.version, keys: endedByRemoval(log.sorted) });
  return ended.keys.has(key);
}

function endedByRemoval(items) {
  const [waiting, removed, denied, keys] = [new Map(), new Set(), new Set(), new Set()];
  for (const { key, event } of items) {
    const message = event.message || (event.to_subagent && event.to_subagent.message);
    if (message) waiting.set(key, agentKey(hex(message.machine), message.to.agent));
    else if (event.agent_dismissed) {
      const gone = agentKey(hex(event.agent_dismissed.machine), event.agent_dismissed.agent);
      for (const [of, agent] of waiting) if (agent === gone) removed.add(of);
    } else if (event.decision && !event.decision.allow) denied.add(idOf(event.decision.message));
    else if (event.progress && FINAL.includes(event.progress.state)) {
      const of = idOf(event.progress.message);
      if (event.progress.state === 'rejected' && removed.has(of) && !denied.has(of)) keys.add(of);
      waiting.delete(of);
    }
  }
  return keys;
}
