// The subagents of an agent as a small tree, and one of them with what it did, what the
// Human wrote to it, and a field to write more.

// A text without the marks of its formats, for a preview on one line.
const unmarked = (text) => text.split('\n').map((line) => line.replace(/^\s*[#>]*\s*(?:[-*] )?/, '').replace(/\*\*|~~|\x60/g, '')).join('\n');

// As in murmur-proto: it gets a message whole from one hook, whose output has a limit.
const MAX_SUBAGENT = 7000;
const costOf = (text) => new TextEncoder().encode(text).length + 2 * text.split('\n').length;
const ENDS = {
  done: ['CHECK_CIRCLE', 'good', 'Done'], failed: ['WARNING_CIRCLE', 'bad', 'Stopped by an error'], with_claude: ['CIRCLE_DASHED', 'plain', 'Ended with its Claude'],
};
const drafts = new Map();

const endedOf = (machine, agent) => {
  const facts = factsOf(machine);
  return ((facts && facts.ended_subagents) || {})[agent] || [];
};
const kindOf = ({ kind }) => oneLine(kind || '', 40) || 'Subagent';

// Those that run first, and then the newest that ended.
function subagentsView(who) {
  const found = agentAt(who);
  if (!found) return empty('ROBOT', 'This agent is not enabled now', 'Its subagents appear again once it is back.');
  const { machine, agent } = found;
  if (machine.is_foreign) return empty('LOCK', `Only ${otherOf(machine)} sees these`, 'What an agent does in detail stays with the Human it belongs to.');
  if (!machine.online) return empty('WIFI_SLASH', `${machine.name} cannot be reached`, 'Its subagents appear here when that machine is back.');
  const running = subagentsOf(machine, agent.name);
  const ended = [...endedOf(machine, agent.name)].reverse();
  if (!running.length && !ended.length) {
    return empty('TREE_STRUCTURE', 'No subagents now', `When ${nameIn(who)} gives a part of its work to a subagent, you see it here. You can write to it while it runs.`);
  }
  const mark = agentLook(machine, agent);
  return column('subagents', WIDEST,
    h('div', { key: 'root', class: 'line tree-root' }, icon(mark.icon, 20, mark.tone, mark.word), word(titleOfAgent(agent), 'medium'), h('span', { class: 'small soft' }, running.length ? `${plural(running.length, 'subagent works', 'subagents work')} for it` : 'No subagent works for it now')),
    h('ul', { key: 'tree', class: 'tree', 'aria-label': `Subagents of ${who}` },
      running.map((one) => h('li', { key: one.id }, branch(one, ['LIGHTNING', 'agent', 'Works']))),
      ended.map((one) => h('li', { key: one.id, class: 'over' }, branch(one, ENDS[one.how] || ENDS.done)))));
}

function branch(one, [glyph, tone, state]) {
  const { id, task, doing, since, at: end, said } = one;
  const time = end ? `${state} ${when(end)}, after ${tookOf(since, end)}` : `${state} for ${span(since)}`;
  const last = oneLine(end ? unmarked(said || '') : doing || '', 160);
  return row({ height: null, bleed: true, leads: true, 'data-item': '', name: `${kindOf(one)}, ${oneLine(task || '', 80)}, ${time}` }, () => openSubagent(id),
    icon(glyph, 18, tone), h('span', { class: 'lines grow' },
      h('span', { class: 'medium two-lines' }, oneLine(task || '', 160) || kindOf(one)),
      h('span', { class: 'small soft' }, task ? `${kindOf(one)} · ` : '', h('span', { class: tone === 'plain' ? '' : tone }, time)),
      last && h('span', { class: 'small soft two-lines' }, end ? `“${last}”` : last)));
}

const tookOf = (since, end) => (end - since < MINUTE ? 'under a minute' : `${Math.floor((end - since) / MINUTE)} min`);

function openSubagent(id) {
  Object.assign(work, { subagent: id, shown: WORK_STEP });
  draw();
}

const nameOfTold = (item) => {
  try {
    return JSON.parse(item.event.to_subagent.subagent);
  } catch {
    return {};
  }
};
// Without its machine, which is above already.
const shortOf = (who) => oneLine(titleOfAgent(agentAt(who).agent), 40);
// What the Human wrote to it, oldest first.
const toldTo = (who, id) => log.sorted.filter((item) => item.event.to_subagent && receiverOf(item.event.to_subagent.message) === who && nameOfTold(item).id === id);

function subagentOfWork(who) {
  const { machine, agent } = agentAt(who) || {};
  const id = work.subagent;
  if (!agent) return null;
  return subagentsOf(machine, agent.name).find((one) => one.id === id) || endedOf(machine, agent.name).find((one) => one.id === id) || null;
}

function subagentView(who) {
  const id = work.subagent;
  const one = subagentOfWork(who) || { id, kind: '', gone: true };
  const [glyph, tone, state] = one.gone ? ['CIRCLE_DASHED', 'plain', 'Ended'] : one.how ? ENDS[one.how] || ENDS.done : ['LIGHTNING', 'agent', 'Works'];
  const isOver = Boolean(one.gone || one.how);
  const track = trackOf(id);
  const reason = whyNoWork(who);
  const messages = toldTo(who, id);
  const time = one.gone ? '' : one.at ? `, after ${tookOf(one.since, one.at)}` : ` for ${span(one.since)}`;
  return h('div', { key: `subagent ${id}`, class: 'fills work' },
    h('header', { class: 'line head' }, iconButton('ARROW_LEFT', 'Back', goBack, { tip: 'Back (Esc)' }),
      h('div', { class: 'lines grow' }, h('h1', { class: 'title two-lines' }, oneLine(one.task || '', 200) || kindOf(one)),
        h('p', { class: 'line small soft wraps' }, badge(glyph, `${state}${time}`, tone), h('span', null, `${kindOf(one)} of ${nameIn(who)}`)))),
    !isOver && one.doing && h('p', { key: 'doing', class: 'small soft cut' }, `Last: ${oneLine(one.doing, 200)}`),
    reason ? h('div', { key: 'none', class: 'fills' }, reason) : workScroll('sub', 'What the subagent did',
      !(isOver && one.said && track.loaded && !track.entries.size) && trackView({ at: `sub ${id}`, track, name: kindOf(one) }, !isOver),
      isOver && one.said && !track.entries.size && h('div', { key: 'said', class: 'lines' }, word('Its last words', 'small soft'), h('p', { class: 'text' }, clean(one.said))),
      messages.map((item) => toldLine(who, item))),
    !reason && writeTo(who, one, isOver));
}

function toldLine(who, item) {
  const { message } = item.event.to_subagent;
  const [glyph, tone, said] = {
    queued: ['CLOCK', 'plain', 'Waits for its machine'], ready: ['CLOCK', 'plain', 'Waits for its next tool use'], received: ['CLOCK', 'plain', 'Waits for its next tool use'],
    delivered: ['CHECKS', 'plain', 'It has this'], expired: ['WARNING', 'warn', 'It ended before this arrived'], rejected: ['PROHIBIT', 'bad', `${nameIn(who)} takes no messages`],
  }[item.state] || ['CLOCK', 'plain', 'Sent'];
  const again = () => tell(who, work.subagent, message.text, true);
  return h('div', { key: item.key, class: 'message mine told' },
    h('p', { class: 'small soft' }, `You, ${when(item.timestamp.millis)}`), h('p', { class: 'text' }, clean(message.text)),
    h('div', { class: 'line wraps' }, badge(glyph, said, tone), item.state === 'expired' && button(`Send through ${shortOf(who)}`, again, { small: true, blocked: blocked() })));
}

function tell(who, id, text, through, after) {
  const { agent, machine } = address(who);
  return act({
    kind: 'tell', to: through ? nameIn(who) : 'the subagent', path: 'asks/subagents', body: { ask: 'tell', agent: { agent, machine }, subagent: id, text, through }, after,
  });
}

function writeTo(who, { id }, isOver) {
  const key = `${who} ${id}`;
  const text = drafts.get(key) || '';
  const cost = costOf(text);
  const isSending = isPending(({ kind }) => kind === 'tell');
  const reason = blocked() || (isSending && 'It is being sent') || (!text.trim() && 'Write something first') || (cost > MAX_SUBAGENT && 'This is too long for a subagent');
  const send = () => {
    if (!reason) tell(who, id, text.trimEnd(), isOver, () => drafts.delete(key));
  };
  return h('div', { key: 'write', class: 'well composer' },
    isOver && h('p', { class: 'small soft' }, `It is finished. Only ${shortOf(who)} can still reach it, and passes this on.`),
    h('textarea', {
      id: 'subagent-text', rows: 1, value: text, placeholder: isOver ? `Send through ${shortOf(who)}` : 'Write to this subagent', 'aria-label': 'Write to this subagent',
      oninput: (event) => {
        drafts.set(key, event.target.value);
        draw();
      },
      onkeydown: (event) => {
        if (!isSendKey(event)) return;
        event.preventDefault();
        send();
      },
    }),
    h('div', { class: 'line actions' }, h('span', { class: `small grow ${cost > MAX_SUBAGENT ? 'bad' : 'soft'}` }, cost > MAX_SUBAGENT * 0.8 ? `${cost} of ${MAX_SUBAGENT} bytes` : isOver ? '' : 'It gets this at its next tool use'),
      button(isSending ? 'Sending' : 'Send', send, { icon: 'PAPER_PLANE_RIGHT', look: 'primary', small: true, blocked: reason })));
}
