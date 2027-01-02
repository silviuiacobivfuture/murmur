// The model and the effort: of an agent and its subagents, of new agents of a room, and of
// the router.

const MODEL_NAMES = [['fable', 'Fable'], ['opus', 'Opus'], ['sonnet', 'Sonnet'], ['haiku', 'Haiku']];
const EFFORTS = [['low', 'Low', 'The quickest.'], ['medium', 'Medium', ''], ['high', 'High', ''], ['xhigh', 'Extra high', ''], ['max', 'Max', 'Thinks longest and costs most.']];
const nameOfModel = (model) => (MODEL_NAMES.find(([id]) => id === model) || [null, oneLine(model, 60)])[1];

// Two menus, and a field for a model that has no short name. `change` gets the whole tune.
// `usual` says what counts if nothing is chosen.
function tuneFields(id, tune, change, usual, why = null) {
  const { model = null, effort = null } = tune;
  const isListed = !model || MODEL_NAMES.some(([name]) => name === model);
  const isOther = tune.isOther || !isListed;
  const put = (more) => {
    const next = { ...tune, ...more };
    for (const key of ['model', 'effort', 'isOther']) if (!next[key]) delete next[key];
    change(next);
  };
  return [
    setting('Model', 'The short names mean the newest one.', menuButton(`${id}-model`, `Model: ${model ? nameOfModel(model) : 'The usual one'}`, isOther ? 'Another one' : model ? nameOfModel(model) : 'The usual one',
      [[null, 'The usual one', usual], ...MODEL_NAMES.map(([value, name]) => [value, name, '']), ['', 'Another one', 'You type its full name.']], isOther ? '' : model,
      (value) => put(value === '' ? { model: isListed ? null : model, isOther: true } : { model: value, isOther: false }), why)),
    isOther && checkedField(`${id}-name`, 'Full name of the model', model || '', (value) => put({ model: value.trim(), isOther: true }), { help: 'As `/model` in Claude Code takes it.', maxlength: 100 }),
    setting('Effort', 'How hard it thinks. Some models have none.', menuButton(`${id}-effort`, `Effort: ${effort || 'The usual one'}`, (EFFORTS.find(([value]) => value === effort) || [null, 'The usual one'])[1],
      [[null, 'The usual one', usual], ...EFFORTS], effort, (value) => put({ effort: value }), why)),
  ];
}
const plainTune = ({ model, effort }) => ({ ...(model && { model }), ...(effort && { effort }) });

// What is set now, in the head of a chat. It opens the sheet.
function tuneButton(who, bareIcon) {
  const seat = seatOf(who);
  if (!seat) return null;
  const { state: now } = aboutSeat(seat);
  const words = tuneWords((now && now.now) || (seat.tuned && seat.tuned.tune));
  return button(words || 'Model', () => openTune(seat), { icon: 'GEAR', bareIcon, 'aria-label': `Model and effort of ${seat.name}: ${words || 'not known yet'}`, tip: `Model and effort${words ? `: ${words}` : ''}`, blocked: seat.isOff && `${seat.isOff} cannot be reached` });
}

const USUAL = 'What Claude Code uses there.';
const SHEETS = { agent: 'Model and effort', subagents: 'Model of its subagents' };

// `of` is agent, subagents or { subagent: id }.
function openTune(seat, of = 'agent') {
  const sheet = { kind: 'tune', isSheet: true, seat, of, tune: null, view: tuneView };
  if (isLockedSeat(seat)) openOverlay({ ...pinPrompt('unlock'), then: () => openTune(seat, of) });
  else {
    openOverlay(sheet);
    lookAgain(seat);
  }
}
const chosenFor = (now, of) => (typeof of === 'string' ? now.chosen[of] : (now.chosen.each || {})[of.subagent]) || {};

function tuneView(sheet) {
  const { seat, of } = sheet;
  const { state: now, failure } = aboutSeat(seat);
  const title = `${SHEETS[of] || 'Model of this subagent'}: ${seat.name}`;
  if (!now) return [overlayTitle(title), failure ? h('div', { key: 'failure', role: 'alert' }, failureLines(failure)) : note('Asking what it uses'), overlayButtons(failure && button('Try again', () => lookAgain(seat)))];
  const chosen = chosenFor(now, of);
  const tune = sheet.tune || chosen;
  const uses = of === 'agent' ? now.now : typeof of === 'object' ? (now.subagents || {})[of.subagent] : chosen;
  const isSame = JSON.stringify(plainTune(tune)) === JSON.stringify(plainTune(chosen));
  const why = cannotSet(now, seat, of);
  const reason = blocked() || why || (isSame && 'Nothing is different') || (tune.isOther && !tune.model && 'Type the name of the model first') || (isPending(({ kind }) => kind === 'drive') && 'It is being set');
  const usual = of === 'agent' ? USUAL : 'What the agent and its kind of subagent say.';
  sheet.submit = () => { if (!reason) setTune(seat, of, plainTune(tune)); };
  return [
    overlayTitle(title),
    h('p', { key: 'now' }, tuneWords(uses) ? `It uses ${tuneWords(uses)} now.` : 'murmur does not know what it uses now.'),
    tuneFields('tune', tune, (next) => {
      sheet.tune = next;
      draw();
    }, usual, why),
    why ? h('p', { key: 'why', class: 'line top warn', role: 'status' }, icon('WARNING', 16, 'own'), h('span', null, why)) : note(now.way === 'live' ? 'It counts from the next step on. Nothing stops.' : 'The agent has to start again for this. It keeps its conversation, and murmur asks you first.'),
    !why && of === 'agent' && note(now.way === 'live' ? `${MODEL_NOTE} ${FOOTER_NOTE}` : MODEL_NOTE),
    of === 'agent' && !seat.one && line(button('Its subagents', () => openTune(seat, 'subagents'), { icon: 'TREE_STRUCTURE', small: true })),
    overlayButtons(button('Set', sheet.submit, { id: 'tune-set', look: 'primary', blocked: reason })),
  ];
}

// Why nothing can be chosen, and what to do in place of it.
function cannotSet(now, seat, of) {
  if (now.way === 'live') return null;
  if (of !== 'agent') return 'Subagents can only be set while the Claude of their agent runs the part of murmur for it. Run `claude update` there, and restart the agent.'.replaceAll('`', '');
  if (seat.one) return `Only ${personOf(seat.one.human)} can set it. The agent has to start again for that.`;
  return now.way === 'terminal' ? 'murmur cannot set it in this Claude. Type /model or /effort in the terminal of the agent.' : null;
}

function setTune(seat, of, tune, sure = false, done = () => {}) {
  act(seat.action('set', { ...(of !== 'agent' && { of }), tune, ...(sure && { sure }) }, {
    done: `${seat.name}: ${tuneWords(tune) || 'its usual model and effort'}`, failed: `The model of ${seat.name} is unchanged`,
    after: (reply) => {
      if (reply.drive === 'restarts') {
        askRestart(seat, { of, tune }, reply.lines, done);
        return;
      }
      if (state.overlay && state.overlay.kind === 'tune') state.overlay = null;
      done();
      lookAgain(seat);
    },
    refuse: (failure) => addProblem(`The model of ${seat.name} is unchanged`, failure),
  }));
}

const askRestart = (seat, { of = 'agent', tune }, lines, done) => openOverlay(askChange({
  title: `Start ${seat.name} again?`, effects: { title: 'What happens:', lines }, yes: 'Start it again', run: () => setTune(seat, of, tune, true, done),
}));

// A part of the page about an agent.
function tunePart(who) {
  const seat = seatOf(who);
  if (!seat) return null;
  const { state: now } = aboutSeat(seat);
  const uses = tuneWords((now && now.now) || (seat.tuned && seat.tuned.tune));
  const why = seat.isOff && `${seat.isOff} cannot be reached`;
  return section('Model and commands', 'Model and commands', null, block({ key: 'tune' },
    setting('Model and effort', uses || 'Not known yet', button('Change', () => openTune(seat), { 'aria-label': `Change the model and effort of ${who}`, blocked: why })),
    setting('Its subagents', (now && tuneWords(now.chosen.subagents)) || 'They use their own.', button('Change', () => openTune(seat, 'subagents'), { 'aria-label': `Change the model of the subagents of ${who}`, blocked: why })),
    setting('Commands', now && now.commands.length ? `It has ${plural(now.commands.length, 'command', 'commands')}. Type / in its chat.` : 'Type / in its chat to see them.', button('Open the chat', () => {
      const draft = draftFor(who);
      if (isEmptyDraft(draft)) talk.drafts.set(who, { ...draft, text: '/' });
      openConversation(who);
      wantFocus('composer');
    }, { 'aria-label': `Open the commands of ${who}` }))));
}

// In the head of a subagent.
function subagentTune(who, id) {
  const seat = seatOf(who);
  if (!seat) return null;
  const { state: now } = aboutSeat(seat);
  const words = tuneWords(((now && now.subagents) || (seat.tuned && seat.tuned.subagents) || {})[id]);
  return button(words || 'Model', () => openTune(seat, { subagent: id }), { icon: 'GEAR', small: true, tip: 'Model and effort of this subagent' });
}

// With what new agents of this room start.
const roomTune = { of: null, tune: null, failure: null };
async function loadRoomTune(of) {
  Object.assign(roomTune, { of, tune: null, failure: null });
  const next = {};
  try {
    next.tune = (await call('asks/drive', { ask: 'room' })).tune;
  } catch (failure) {
    next.failure = failure;
  }
  if (roomTune.of === of) Object.assign(roomTune, next);
  draw();
}
function roomTunePart() {
  if (roomTune.of !== here.turn && isOnline()) setTimeout(() => roomTune.of !== here.turn && loadRoomTune(here.turn));
  const { tune, failure } = roomTune;
  if (failure) return block({ key: 'room-tune' }, failureLines(failure), line(button('Try again', () => loadRoomTune(here.turn))));
  return section('room-tune', 'New agents start with', null, block({ key: 'room-tune' }, tuneFields('room-tune', tune || {}, (next) => {
    const isWaiting = next.isOther && !next.model;
    roomTune.tune = next;
    draw();
    if (!isWaiting && !next.isOther) saveRoomTune(next);
  }, USUAL, tune ? null : 'Asking'), tune && tune.isOther && line(button('Save', () => saveRoomTune(tune), { look: 'primary', small: true, blocked: !tune.model && 'Type the name first' })),
  note('You can choose another one for each new agent. Agents that run keep what they have.')));
}
const saveRoomTune = (tune) => act({
  kind: 'drive', path: 'asks/drive', body: { ask: 'set_room', tune: plainTune(tune) }, done: `New agents start with ${tuneWords(tune) || 'the usual model'}`, failed: 'What new agents start with is unchanged',
  after: () => loadRoomTune(here.turn),
  refuse: (failure) => {
    addProblem('What new agents start with is unchanged', failure);
    loadRoomTune(here.turn);
  },
});

// The router of a machine. `save` gets the request.
function routerTune(id, tune, save) {
  const draft = routerDrafts.get(id);
  const shown = draft || tune || {};
  const send = (next) => {
    routerDrafts.delete(id);
    save({ ask: 'tune', tune: plainTune(next) });
  };
  return h('div', { key: 'router-tune', class: 'lines' }, tuneFields(id, shown, (next) => {
    if (next.isOther) {
      routerDrafts.set(id, next);
      draw();
    } else send(next);
  }, 'Sonnet, which is enough for most.'), draft && line(button('Save', () => send(draft), { look: 'primary', small: true, blocked: !draft.model && 'Type the name first' })), note(ROUTER_NOTE));
}
const routerDrafts = new Map();
