// The subagents of an agent as a small tree, and one of them with what it did, what the
// Human wrote to it, and a field to write more.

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
  // It reads the formats of what they said.
  if (!chat.made) return lateView(chat);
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

// One line for all subagents of an agent, and if it is open, each of them: those that
// work first, then the newest that ended.
function subagentLines(of) {
  const { machine, agent } = agentAt(of) || {};
  if (!agent || machine.is_foreign || !machine.online) return [];
  const all = [...subagentsOf(machine, agent.name), ...[...((factsOf(machine)?.ended_subagents || {})[agent.name] || [])].reverse()];
  return all.length ? [{ of, all }, ...(talk.unfolded.has(of) ? all.map((one) => ({ of, one })) : [])] : [];
}

// What stands for it there.
function subagentLine({ of, all, one }, css) {
  if (one) {
    const [glyph, tone, how] = one.how ? ENDS[one.how] || ENDS.done : ['LIGHTNING', 'agent', 'Works'];
    const name = oneLine(one.task || '', 80) || kindOf(one);
    const time = one.at ? when(one.at) : `for ${span(one.since)}`;
    return row({
      key: `${of} ${one.id}`, height: 52, name: `Subagent of ${nameIn(of)}: ${name}, ${how} ${time}`, css: { ...css, 'padding-left': rem(36) },
      selected: state.view === 'Work' && work.subagent === one.id,
    }, () => openWork(of, 'subagents', one.id), icon(glyph, 16, tone), h('span', { class: 'lines grow' }, word(name, 'small medium'), h('span', { class: 'small soft cut' }, `${kindOf(one)} · ${how} ${time}`)));
  }
  const isOpen = talk.unfolded.has(of);
  const busy = all.filter(({ how }) => !how).length;
  const title = busy ? `${plural(busy, 'subagent works', 'subagents work')}` : `${plural(all.length, 'subagent', 'subagents')}, ended`;
  return row({ key: `${of} subagents`, height: 36, name: `${title}, of ${nameIn(of)}`, 'aria-expanded': String(isOpen), css: { ...css, 'padding-left': rem(20) } }, () => {
    if (!talk.unfolded.delete(of)) talk.unfolded.add(of);
    draw();
  }, icon('CARET_RIGHT', 14, isOpen ? 'plain down' : 'plain'), icon('TREE_STRUCTURE', 14, busy ? 'agent' : 'plain'), word(title, 'small soft'));
}

function branch(one, [glyph, tone, state]) {
  const { id, task, doing, since, at: end, said } = one;
  const time = end ? `${state} ${when(end)}, after ${tookOf(since, end)}` : `${state} for ${span(since)}`;
  const last = oneLine(end ? chat.made.plainText(said || '') : doing || '', 160);
  return row({ height: null, bleed: true, leads: true, 'data-item': '', name: `${kindOf(one)}, ${oneLine(task || '', 80)}, ${time}` }, () => openSubagent(id),
    icon(glyph, 18, tone), h('span', { class: 'lines grow' },
      h('span', { class: 'medium two-lines' }, oneLine(task || '', 160) || kindOf(one)),
      h('span', { class: 'small soft' }, task ? `${kindOf(one)} · ` : '', h('span', { class: tone === 'plain' ? '' : tone }, time)),
      last && h('span', { class: 'small soft two-lines' }, end ? `“${last}”` : last)));
}

const tookOf = (since, end) => (end - since < MINUTE ? 'under a minute' : `${Math.floor((end - since) / MINUTE)} min`);

function openSubagent(id) {
  Object.assign(work, { subagent: id, shown: WORK_STEP, direct: false });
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
  if (!chat.made) return lateView(chat);
  if (!workScript.made) return lateView(workScript);
  const { whyNoWork, workScroll, trackView } = workScript.made;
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
        h('p', { class: 'line small soft wraps' }, badge(glyph, `${state}${time}`, tone), h('span', null, `${kindOf(one)} of ${nameIn(who)}`))),
      !isOver && latePart(driveScript, 'subagentTune', who, id)),
    !isOver && one.doing && h('p', { key: 'doing', class: 'small soft cut' }, `Last: ${oneLine(one.doing, 200)}`),
    reason ? h('div', { key: 'none', class: 'fills' }, reason) : workScroll('sub', 'What the subagent did',
      !(isOver && one.said && track.loaded && !track.entries.size) && trackView({ at: `sub ${id}`, track, name: kindOf(one) }, !isOver),
      isOver && one.said && !track.entries.size && h('div', { key: 'said', class: 'lines' }, word('Its last words', 'small soft'), h('div', { class: 'said-text' }, chat.made.paintText(clean(one.said)))),
      messages.map((item) => toldLine(who, item))),
    !reason && writeTo(who, one, isOver));
}

function toldLine(who, item) {
  const { message } = item.event.to_subagent;
  const mark = chat.made.markOfAside(item.state);
  const again = () => tell(who, work.subagent, message.text, true);
  return h('div', { key: item.key, class: 'message mine told' },
    h('p', { class: 'small soft' }, `You, ${when(item.timestamp.millis)}`), h('p', { class: 'text' }, clean(message.text)),
    h('div', { class: 'line wraps' }, badge(mark.icon, mark.word, mark.tone), item.state === 'expired' && button(`Send through ${shortOf(who)}`, again, { small: true, blocked: blocked() })));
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
  const send = (through) => {
    if (!reason) tell(who, id, text.trimEnd(), through, () => drafts.delete(key));
  };
  return h('div', { key: 'write', class: 'well composer' },
    isOver && h('p', { class: 'small soft' }, `It is finished. Only ${shortOf(who)} can still reach it, and passes this on.`),
    h('textarea', {
      // On a phone it has no button for files at its left.
      id: 'subagent-text', css: { 'grid-column': '1 / 3' }, rows: 1, value: text, placeholder: isOver ? `Send through ${shortOf(who)}` : 'Write to this subagent', 'aria-label': 'Write to this subagent',
      oninput: (event) => {
        drafts.set(key, event.target.value);
        draw();
      },
      onkeydown: (event) => {
        if (!isSendKey(event)) return;
        event.preventDefault();
        send(isOver);
      },
    }),
    h('div', { class: 'line actions' }, h('span', { class: `small grow ${cost > MAX_SUBAGENT ? 'bad' : 'soft'}`, css: { 'grid-column': '1 / -1' } }, cost > MAX_SUBAGENT * 0.8 ? `${cost} of ${MAX_SUBAGENT} bytes` : isOver ? '' : 'It gets this at its next tool use'),
      button(isSending ? 'Sending' : 'Send', () => send(isOver), { icon: 'PAPER_PLANE_RIGHT', look: 'primary', small: true, blocked: reason })),
    // The agent gets it and gives it on, for what the subagent alone must not decide.
    !isOver && text.trim() && h('div', { class: 'line', css: { 'grid-column': '1 / -1' } }, button('Send through its agent', () => send(true), { small: true, tip: 'Its agent reads it, and gives it to the subagent', blocked: reason })));
}
