// Changes that only the Human can allow: a card for each that waits, and the
// sheet that shows what would happen. The same sheet opens before the Human
// makes such a change here.

const FINISHERS = { reviewer: 'A reviewer', human: 'You' };
const policyWord = (policy, none) => (policy ? look('policy', policy).word : none);

// Who asks: an address, or null if no agent did.
const wisherOf = ({ by, machine }) => (by.agent ? `${by.agent}@${machine}` : null);
const isRun = ({ change }) => Boolean(change && change.change === 'run');
// "api on desk asks for a change", and the same for the others.
// A command after `/murmur` in a Claude. All of it is on its card, so one tap allows it.
const isTyped = ({ change }) => Boolean(change && change.change === 'typed');
function wisherIn(info, room) {
  const who = wisherOf(info);
  if (isTyped(info)) return `Typed in ${who ? nameIn(who, room) : `a Claude on ${info.machine}`}`;
  if (who) return `${nameIn(who, room)} ${isRun(info) ? 'wants to run a command' : 'asks for a change'}`;
  return info.by === 'human' ? 'You asked for a change' : `Somebody on ${info.machine} asks for a change`;
}

// What a change is about: { what, before, after, means, rest }. What was before is
// known only of the room that is shown.
function changeFacts(change, room = here.id) {
  const isKnown = room === here.id;
  const now = isKnown ? roomNow() : {};
  const who = change.agent && at(change.agent);
  const onOff = (isOn) => (isOn ? 'On' : 'Off');
  switch (change.change) {
    case 'approval': return approvalFacts(change, isKnown);
    case 'lead': return { what: 'The lead', before: isKnown && state.status.lead && at(state.status.lead), after: who, means: `${who} then splits up work and gathers the results. It can allow nothing for you.` };
    case 'start_lead': return { what: 'A new lead', after: `starts on ${change.machine}`, means: `A new Claude starts on ${change.machine}, leads from then on and uses your Claude plan.` };
    case 'include': return { what: who, before: 'Not yet', after: 'Counts too', means: 'What is set between the agents of this room then counts for it as well.' };
    case 'work': return { what: `Project of ${who}`, before: isKnown && workOf(who) && (workOf(who).project || 'None'), after: change.project ? change.project.key : 'None', means: change.project ? `It can then read and change the tasks in ${change.project.key}, and gets work from there.` : 'It then gets no more tasks.' };
    case 'room_tasks': return { what: 'Tasks of the room', before: onOff(!change.on), after: onOff(change.on), means: change.on ? 'Its agents then work on tasks from Plane, each in its own project.' : 'Its agents get no more tasks. What is in Plane stays there.' };
    case 'room_finisher': return { what: 'Who finishes tasks', before: FINISHERS[now.finisher], after: FINISHERS[change.finisher], means: change.finisher === 'human' ? 'Each finished task then waits for you.' : 'A task is then done without you once a reviewer accepts it.' };
    case 'room_lead_begins': return { what: 'Tasks that others write', before: change.allowed ? 'Ask you first' : 'The lead begins', after: change.allowed ? 'The lead begins' : 'Ask you first', means: change.allowed ? 'Whoever can write in Plane can then set your agents to work.' : 'murmur asks you before one begins.' };
    case 'pace': return paceFacts(change, now);
    case 'plane': if (!change.address) return { what: 'Plane', after: 'No account in this room', means: 'Its agents get no more tasks. They stay in Plane.' }; return { what: 'Plane', after: `${change.address}, ${change.workspace}`, means: 'Tasks are then read from there and written to it.' };
    case 'projects': return { what: 'Projects of the room', after: change.projects.map(({ key }) => key).join(', ') || 'Only those of its agents', means: 'The lead and the agents see the tasks in them.' };
    case 'you': return { what: 'You in Plane', after: change.person ? change.person.name : 'Nobody', means: 'Tasks of this account count as yours, and may begin without asking you.' };
    case 'move_agent': return { what: who, after: `goes to ${rooms().some(({ id }) => id === change.room) ? roomCalled(change.room) : 'another room'}`, means: 'Its project and roles here end, and so do its open messages.' };
    case 'for_guest': { const [after, means] = guestWords(change.wish); return { what: who, after, means: `${oneLine(change.name, 60)} asks for it. ${means}` }; }
    case 'rename_room': return { what: 'Name of the room', before: isKnown ? state.status.room : roomCalled(room), after: change.name, means: 'Everything in it stays. Others join with the new name.' };
    case 'leave': return { what: change.machine, after: 'leaves the room', means: `What ${change.machine} has of this room is deleted there.` };
    case 'plane_key': return { what: 'The key of Plane', after: `goes to ${change.machine} too`, means: `${change.machine} can then do in Plane all that the key allows. If you did not choose that, say no.` };
    case 'typed': return { what: 'Runs once on', after: change.machine, command: change.command };
    case 'run': return { what: `One command on ${change.machine}`, after: `as ${oneLine(change.user || 'the user that runs murmur', 60)}, in ${oneLine(change.folder || 'the home folder', 200)}`, means: `${change.machine} runs exactly this, once. The agent gets what it says.`, command: change.command };
    default: return { what: 'Something this page does not know', after: 'Reload the page' };
  }
}

// When agents write and test in a project.
function paceFacts({ key, phase, rule }, { paces = [] }) {
  const what = `When agents write and test in ${oneLine(key, 20)}`;
  const word_ = { write: 'Write', test: 'Test' };
  const pace = paces.find(({ project }) => project === key);
  if (phase) return { what, before: pace && word_[pace.phase], after: word_[phase], means: 'murmur tells your agents. It cannot stop what they run.' };
  const said = ({ on, auto, writers, quiet_above: quiet, testers, processor }) => (on ? `Write at once: ${writers}. No tests above: ${quiet}. Test at once: ${testers}. Processor: ${processor} percent. ${auto ? 'murmur changes the phase.' : 'You change the phase.'}` : 'Agents write and test as they like.');
  return { what, before: pace && said(pace.rule), after: said(rule), means: 'murmur tells your agents. It cannot stop what they run.' };
}

// The same words as in the program, see `GuestWish::words`.
function guestWords(wish) {
  if (wish === 'start') return ['starts again', 'It starts the way it ran before, with the same rights.'];
  if (wish === 'remove') return ['leaves the room', 'Its place, roles and settings here end. Its files stay.'];
  return wish && wish.policy === 'auto'
    ? ['gets messages at once', 'Messages then reach it without a question to you.']
    : ['asks you less', 'Messages then reach it with fewer questions to you.'];
}

function approvalFacts({ of, policy }, isKnown) {
  if (of === 'room') {
    return {
      what: 'Between the agents of this room', before: isKnown && policyWord(roomNow().approval, 'Not set'), after: policyWord(policy, 'Not set'),
      rest: 'agents of other Humans.', isTrust: policy === 'auto',
    };
  }
  const { machine, agent } = of;
  const found = isKnown && agent && agentAt(at(agent));
  const place = isKnown && machine && machines().find(({ name }) => name === machine);
  const none = agent ? 'As its machine' : 'Default (Ask)';
  const before = (found && policyWord(found.agent.policy.source === 'agent' && found.agent.policy.policy, none)) || (place && policyWord(machinePolicy(place), none));
  return { what: `Messages to ${agent ? at(agent) : `agents on ${machine}`}`, before, after: policyWord(policy, none), rest: 'all others.', isTrust: policy === 'auto' };
}

const FLOWS = [['auto', 'From then on, without asking you:'], ['inbox', 'Without asking you, on its next turn:'], ['ask', 'You are asked first:'], ['block', 'No longer possible:']];

// The same said once: who writes to whom, without a line for each receiver. Nobody
// writes to itself, so a line with all names on both sides leaves nothing out.
function inShort(flows, isAllowed) {
  const names = (list) => [...list].sort().join('\n');
  const together = (list, keyFor) => [...list.reduce((all, one) => all.set(keyFor(one), [...(all.get(keyFor(one)) || []), one]), new Map()).values()];
  const everybody = ({ from, to }) => [...from.map(at), at(to)];
  const groups = together(flows, (flow) => names(everybody(flow)));
  const some = groups.filter((group) => group.length > 1).map((group) => {
    const all = everybody(group[0]);
    return { all, to: group.map(({ to }) => at(to)), isAll: all.length === group.length };
  });
  const single = groups.filter((group) => group.length === 1).flat();
  const rest = together(single, ({ from }) => names(from.map(at))).map((group) => ({ all: group[0].from.map(at), to: group.map(({ to }) => at(to)) }));
  return [...some, ...rest].map(({ all, to, isAll }) => (called) => (isAll
    ? `${isAllowed ? `These ${all.length} agents may write to each other` : `Messages between these ${all.length} agents`}: ${all.map(called).join(', ')}`
    : `${all.map(called).join(', ')} → ${to.map(called).join(', ')}`));
}

// Who may then write to whom, in groups by what happens: in short, or each.
function flowsOf(outcome, room, isShort) {
  const lead = room === here.id && state.status.lead && at(state.status.lead);
  const named = (who) => (who === lead ? 'the lead' : nameIn(who, room));
  return FLOWS.map(([policy, title]) => ({
    title, flows: outcome.flows.filter(({ after }) => after === policy), isAllowed: ['auto', 'inbox'].includes(policy),
  })).map(({ title, flows, isAllowed }) => ({
    title, lines: isShort ? inShort(flows, isAllowed).map((says) => says(named)) : flows.map(({ from, to }) => `${from.map(at).map(named).join(', ')} → ${nameIn(at(to), room)}`),
  })).filter(({ lines }) => lines.length);
}

// The common part of both sheets.
// `again` opens it once more, after a PIN was set.
function changeSheet(change, outcome, room, again, more) {
  const { what, before, after, means, rest, isTrust, command } = changeFacts(change, room);
  const notes = [means, isTrust && 'This trusts every program on the machines of these agents.', ...(outcome ? outcome.notes : [])].filter(Boolean);
  const good = notes.length > 0 && { title: 'Good to know:', lines: notes };
  const flows = (isShort) => [...flowsOf(outcome || { flows: [] }, room, isShort), good].filter(Boolean);
  const count = (list) => list.reduce((sum, { lines }) => sum + lines.length, 0);
  const isShorter = count(flows(true)) < count(flows(false));
  const needsPin = outcome && outcome.loosens && room === here.id && !state.status.pin_set;
  return askChange({
    changes: [[what, before, after]], code: command, rest, yes: command ? 'Allow once' : 'Yes, change it',
    effects: flows(isShorter), each: isShorter && flows(false),
    blocked: needsPin && 'This room has no PIN', ...more,
    also: needsPin && [note('More would pass without you. So it needs a PIN first, or any program here could allow it.'),
      line(button('Set a PIN', () => openOverlay({ ...pinPrompt('set'), then: again }), { icon: 'LOCK', blocked: guest() }))],
  });
}

// The yes is for the outcome that the Human saw.
const answerChange = (info, room, allow) => act({
  kind: 'change', room, allow, info, path: 'asks/change', body: { ask: 'answer', id: info.id, allow, seen: allow && info.outcome ? info.outcome.seen : '', note: allow ? '' : (talk.notes.get(idOf(info.id)) || '').trim() },
});

// A request that waits. The yes is for the outcome that is on this sheet.
function openChange(info, room = here.id, isAgain = false) {
  const { change, outcome, why, blocked: closed } = info;
  const answer = (allow) => answerChange(info, room, allow);
  const about = {
    title: wisherIn(info, room), why: clean(why).trim(), isAgent: Boolean(why.trim()), run: () => answer(true), no: { label: change && change.change === 'run' ? 'Deny' : 'No', run: () => answer(false) },
  };
  const lines = [isAgain && note('Something changed since you looked. This is what would happen now.'), closed && failureLines(closed)];
  if (!change || !outcome) {
    openOverlay(askChange({ ...about, yes: 'Yes, change it', blocked: 'This machine cannot show what you would allow', also: closed ? lines : note('Update murmur on this machine to see it, or say no.') }));
    return;
  }
  const sheet = changeSheet(change, outcome, room, () => showAgain({ info, room }, false), about);
  if (closed) sheet.blocked = sheet.blocked || closed.message;
  sheet.also = [isAgain && lines[0], sheet.also || lines[1]];
  openOverlay(sheet);
}

// The whole command, and never a part: what is not seen cannot be allowed.
const commandText = (command) => h('div', { key: 'command', class: 'well said' }, h('pre', { 'aria-label': 'The command' }, command));

function changeCard(info, room = here.id) {
  const { change, why, at: time } = info;
  const who = wisherOf(info);
  const key = idOf(info.id);
  const facts = change && changeFacts(change, room);
  const reason = blocked() || (isPending((action) => action.kind === 'change' && action.info && idOf(action.info.id) === key) ? 'Your answer is on its way' : null);
  return block({ key, class: 'approval' },
    h('div', { class: 'line' }, signPicture(signOfChange(info)),
      who && !isTyped(info) ? agentName(who, { kind: 'strong', full: true, room, after: isRun(info) ? 'wants to run a command' : 'asks for a change', grow: true }) : h('span', { class: 'strong grow' }, wisherIn(info, room)),
      h('span', { class: 'faint', 'data-tip': exact(time) }, when(time))),
    h('div', { class: 'well changes' }, facts ? changeLine([facts.what, facts.before, facts.after]) : note('This machine cannot show it. Update murmur here, or say no.')),
    isTyped(info) && info.outcome && info.outcome.notes.map((text) => note(text)),
    facts && facts.command && commandText(facts.command),
    reasonLine('Why', why),
    who && !isTyped(info) && noteField(key, 'If no (optional): why not, or what to do instead'),
    h('div', { key: 'answer', class: 'line' }, isTyped(info) ? button('Allow', () => answerChange(info, room, true), { look: 'primary', blocked: reason || (info.blocked && info.blocked.message) })
      : button(facts && facts.command ? 'Look and allow' : 'See what it does', () => openChange(info, room), { look: 'primary', blocked: reason }),
      button('No', () => answerChange(info, room, false), { look: 'danger', blocked: reason })));
}

// Shows what a change of the Human would do, and makes it after the yes. What
// lets nothing more pass needs none, unless there is something to `warn` of.
// `refuse` gets the reason if it did not happen.
async function propose(change, { warn, refuse } = {}) {
  const send = (seen) => act({ kind: 'change', allow: true, seen, refuse, path: 'asks/change', body: { ask: 'ask', from: 'user', change } });
  try {
    const outcome = await call('asks/change', { ask: 'preview', change });
    if (warn) outcome.notes = [warn, ...outcome.notes];
    if (outcome.guarded || warn) openOverlay(changeSheet(change, outcome, here.id, () => propose(change, { warn, refuse }), { title: 'Change this?', run: () => send(outcome.seen) }));
    else await send(outcome.seen);
  } catch (failure) {
    if (refuse) refuse(failure);
    else addProblem('Nothing was changed', failure);
  }
  draw();
}

// What came of a request: it waits, although the Human made it. If it does what
// they have just seen, that was their yes.
function changeWaits(action, { change: info }) {
  if (action.quiet) return;
  if (action.seen && info.outcome && info.outcome.seen === action.seen) {
    act({ kind: 'change', allow: true, info, refuse: action.refuse, path: 'asks/change', body: { ask: 'answer', id: info.id, allow: true, seen: action.seen } });
  } else openChange(info, here.id, Boolean(action.seen));
}

// The outcome differs from the one that was shown, so nothing happened.
async function showAgain({ info, room }, isOther = true) {
  // Not `loadInbox`, which may still be waiting for an older answer.
  const { items } = await call('inbox', undefined, 25000, '').catch(() => ({ items: [] }));
  const entry = items.find(({ what }) => what.kind === 'change' && idOf(what.change.id) === idOf(info.id));
  if (entry) openChange(entry.what.change, room, isOther);
  else loadInbox();
}

// Why a message waits, once the Human asked: by message, { policy, because }.
const verdicts = new Map();

async function askWhy(item, room) {
  const message = messageOf(item);
  try {
    verdicts.set(idOf(item.id), await call('asks/room', { ask: 'why', from: address(authorOf(item, message)), to: address(receiverOf(message)) }, 25000, room));
  } catch (failure) {
    addProblem('Why it waits is not known', failure);
  }
  draw();
}

function whyItWaits(item, room) {
  const message = messageOf(item);
  if (!authorOf(item, message)) return null;
  const verdict = verdicts.get(idOf(item.id));
  if (!verdict) return button('Why does it wait?', () => askWhy(item, room), { look: 'bare', small: true, blocked: blocked(), class: 'button bare small why-waits' });
  const { policy, because: { line: kind } } = verdict;
  const who = receiverOf(message);
  const { agent, machine } = address(who);
  const says = policy !== 'ask' ? 'It would pass now. It waits because it came before that, or because agents wrote for long without you.' : {
    agent: `${who} is set to Ask.`, room: 'This room is set to Ask between its agents.', machine: `Agents on ${machine} are set to Ask.`,
    kept: `A team that ${agent} was in until 0.4 was set to Ask. Set ${agent} itself to change that.`, default: `Nothing is set for ${who}, and murmur then asks you.`,
  }[kind];
  const change = { room: () => openPart('state'), agent: () => openAbout(who), kept: () => openAbout(who) }[kind] || (() => openView('Settings'));
  return h('div', { key: 'why it waits', class: 'line wraps' }, h('p', { class: 'note grow', role: 'status' }, says),
    room === here.id && policy === 'ask' && button('Change that', change, { small: true }));
}

Object.assign(CARD_TEXTS, {
  change: [({ allow }) => (allow ? 'Nothing was changed' : 'Your no did not arrive'), ({ allow, info }) => (info && isRun(info) ? (allow ? 'Allowed. It runs once' : 'Denied. Nothing ran') : allow ? 'Changed' : 'Refused. Nothing changed')],
});
