// What an agent did, between the messages of its chat. The steps are finer than in the view
// of the work: only equal ones that follow each other are one line.

const chatWork = { ...newWork(), machine: null, agent: null, tab: 'chat', turn: 0, poll: null, inChat: true, drawn: false };
chatWork.atEnd = () => !talk.away;

function forgetChat() {
  stopWork(chatWork);
  Object.assign(chatWork, newWork(), { atEnd: chatWork.atEnd, machine: null, agent: null, turn: here.turn });
}

// Called before every drawing: what the last one did not show is not read any more.
function tendChat() {
  if (chatWork.turn !== here.turn || isLocked()) forgetChat();
  if (!chatWork.drawn) stopWork(chatWork);
  chatWork.drawn = false;
}

// Called while the chat is drawn.
function readChat(who) {
  const { machine, agent } = agentAt(who);
  const id = hex(machine.id);
  if (chatWork.machine !== id || chatWork.agent !== agent.name) {
    forgetChat();
    Object.assign(chatWork, { machine: id, agent: agent.name });
  }
  chatWork.drawn = true;
  if (!mayRead(who) || isUnattended()) stopWork(chatWork);
  else if (!chatWork.poll && !isStuck(trackOf(null, chatWork), who)) followWork(chatWork);
}

setInterval(() => {
  const list = document.getElementById('messages');
  if (chatWork.poll && list) refreshSubagents(chatWork, list);
}, 4000);

// Each line with its time. What stands in the chat as a message is not shown twice.
function chatSteps(who, entries, typed = []) {
  const found = !isGroup(who) && agentAt(who);
  if (!found || found.machine.is_foreign || isLocked()) return [];
  readChat(who);
  const track = trackOf(null, chatWork);
  const blocks = blocksOf(track);
  if (!blocks.length) return [];
  const place = { at: 'chat', track, name: titleOf(who) };
  const said = new Set([...entries.map(({ message }) => message.text), ...typed].map(startOf));
  const isWorking = found.machine.online && found.agent.status === 'working';
  const rows = [];
  let last = [...track.entries.values()].find((entry) => entry.at)?.at || 0;
  // Whatever a clock says, they stay in the order of the transcript.
  const add = (at, block, isLast, isStep = false) => {
    last = Math.max(last, at || 0);
    rows.push({ at: last, isStep, view: () => blockPart(place, block, isLast, isWorking) });
  };
  if (track.older) rows.push({ at: last, view: () => h('p', { key: 'steps-more', class: 'earlier' }, earlierSteps(track)) });
  for (const block of blocks) {
    const isLast = block === blocks.at(-1);
    if (block.kind === 'steps') {
      for (const steps of partedSteps(block.steps)) {
        add(steps[0].at, { kind: 'steps', key: `alike ${steps[0].key}`, steps }, isLast && steps.at(-1) === block.steps.at(-1), true);
      }
    } else if (block.kind === 'agent') add(block.step.at, block, isLast, true);
    // Once it is sent, the message itself stands in the chat.
    else if (block.kind === 'sent') {
      if (isUnanswered(block.step) || hasFailed(block.step)) add(block.step.at, block, isLast, true);
    } else if (block.kind === 'notice') {
      if (block.entry.failed) add(block.entry.at, block, isLast);
    } else if (['agent', 'human'].includes(block.entry.actor) && !said.has(startOf(block.entry.text))) add(block.entry.at, block, isLast);
  }
  return rows;
}

// Equal steps that follow each other, in their order. What failed and what is not over
// stands alone, and thoughts are only in the view of the work.
function partedSteps(steps) {
  const all = [];
  for (const step of steps) {
    if (!step.tool) continue;
    const kind = isUnanswered(step) || hasFailed(step) ? null : deedOf(step.tool)[0] || step.tool.name;
    const known = all.at(-1);
    if (known && kind && known.kind === kind) known.steps.push(step);
    else all.push({ kind, steps: [step] });
  }
  return all.map((one) => one.steps);
}

// Why the steps do not stand between the messages, in one quiet line where they would be.
function whyNoSteps(who) {
  if (isGroup(who)) return null;
  const found = agentAt(who);
  const say = (glyph, text, more) => h('p', { key: 'no-steps', class: 'line wraps small soft no-steps' }, icon(glyph, 14), h('span', { class: 'grow' }, text), more);
  const see = button('See what helps', () => openWork(who, 'work'), { small: true });
  if (!found) return say('ROBOT', 'This agent is closed. What it did can be read again once it is back.');
  if (found.machine.is_foreign) return say('LOCK', `Only ${otherOf(found.machine)} can see what this agent does.`);
  if (isLocked()) return say('LOCK', 'What this agent does needs your PIN. It can hold secrets.', see);
  const { failure, loaded } = trackOf(null, chatWork);
  if (failure) return say(...notRead(who, failure), see);
  return loaded || !isOnline() ? null : h('p', { key: 'no-steps', class: 'faint' }, 'Loading what it did');
}

function notRead(who, failure) {
  const [glyph, title, help] = noTrackWords(who, failure);
  return [glyph, `${title}. ${help}`];
}
