// What a guest asks the machine of an owner to do. That machine decides each time, so
// every answer can be a no, and nothing that was typed is lost by it.

const FAILED_KEPT = 'Your text is kept';
// The other machine may be slow, and its daemon gives up before this.
const FAR = 80000;

// `about`: failed and done are the texts, `draft` is where the text is kept, `item` the
// ID of what was answered, `who` the agent.
const guestAct = (one, machine, guest, about) => ({
  kind: 'guest', path: 'asks/share', room: one.room, patience: FAR, key: one.key, ...about,
  body: { ask: 'guest', machine, guest: { act: guest } },
  after: ({ answer }) => wasAnswered(one.key, about, answer),
  refuse: (failure) => wasNotAnswered(one.key, about, failure),
});

function wasAnswered(key, about, answer) {
  const one = sharedOne(key) || { key };
  if (answer === 'done') {
    if (about.draft) shares.drafts.delete(about.draft);
    return;
  }
  if (answer.asks_owner) {
    shares.waits = [...shares.waits.filter(({ who, danger }) => who !== about.who || danger !== answer.asks_owner), { key, who: about.who, danger: answer.asks_owner, what: about.wish, at: Date.now() }];
    addDone(`${personOf(one.human)} must say yes first. Nothing was done yet`);
    return;
  }
  wasNotAnswered(key, about, refusalWords(answer.refused, one));
}

const ALREADY = ['approval.already_decided', 'dialog.closed', 'question.closed', 'message.unknown', 'question.unknown'];
function wasNotAnswered(key, about, failure) {
  const one = sharedOne(key) || { key };
  if (about.item) cardsOf(key).answered.delete(about.item);
  const text = about.draft && draftAt(about.draft) ? `. ${FAILED_KEPT}` : '';
  addProblem(`${about.failed}${text}`, ALREADY.includes(failure.code)
    ? { code: failure.code, message: 'this was answered already', why: `you and ${personOf(one.human)} both see it, and the first answer counts`, fix: 'nothing' } : failure);
}

Object.assign(CARD_TEXTS, {
  guest: [({ failed }) => failed, ({ done }, { answer }) => (answer === 'done' ? done : '')],
  'give-access': [({ body }) => `${body.with} did not get access`, ({ body }) => `${body.with} ${MAY[body.level]} now`],
  'end-access': [({ body }) => `The access of ${body.with} did not end`, ({ body }) => `The access of ${body.with} ended`],
});

const isAsked = (test) => isPending((action) => action.kind === 'guest' && test(action));
// Why nothing can be asked now, if that is so.
function notNow(one, machine = null) {
  if (blocked()) return blocked();
  if (one.is === 'ended') return 'Your access ended';
  if (one.is !== 'open' || (machine && !viewsOf(one).some((view) => view.machine === machine))) return `${machine || 'The machine'} cannot be reached now`;
  return null;
}

// Until the next look it still waits there, so it is marked as answered here.
function answer(action) {
  cardsOf(action.key).answered.add(action.item);
  act(action);
}

// Why a card cannot be answered now.
const itemBusy = (one, item) => (cardsOf(one.key).answered.has(idOf(item.id)) ? 'Your answer is on its way' : notNow(one));

// From a card in `dialogs.js`, which does not know that the room is borrowed.
function answerShared(item, reply, key) {
  const one = sharedOne(key);
  const id = idOf(item.id);
  const title = nameIn(dialogFrom(item), key);
  answer(guestAct(one, item.machine, { dialog: { dialog: item.id, reply } }, {
    item: id, failed: `Your answer to ${title} did not count`, done: reply.picks ? `Answered ${title}` : `${reply.allow ? 'Allowed it for' : 'Denied it to'} ${title}`,
  }));
}

function decideShared(one, { item, machine }, allow) {
  if (itemBusy(one, item) || !isSteady()) return;
  const from = writerShared(one, item, messageOf(item));
  answer(guestAct(one, machine, { decide: { message: item.id, allow } }, {
    item: idOf(item.id), failed: `The message from ${from} was not answered`, done: `${allow ? 'Allowed' : 'Denied'} the message from ${from}`,
  }));
}

function replyShared(one, { item, machine }, text, draft = null) {
  if (itemBusy(one, item) || !isSteady() || !text.trim()) return;
  const to = nameIn(askerOf(item), one.key);
  answer(guestAct(one, machine, { reply: { question: item.id, text: text.trim() } }, {
    item: idOf(item.id), draft, failed: `${to} did not get your answer`, done: `Answered ${to}`,
  }));
}

function writeShared(one, { agent, machine, who }) {
  const draft = draftKey(one, who);
  const text = draftAt(draft).trim();
  if (!text || notNow(one, machine) || isAsked((action) => action.draft === draft)) return;
  act(guestAct(one, machine, { write: { agent: agent.name, text } }, { draft, who, failed: `${who} did not get your message`, done: `Sent to ${who}` }));
}

// What only full access has. Some of it waits for the owner.
function agentActs(one, { agent, machine, who }) {
  const owner = personOf(one.human);
  const first = `${owner} must say yes first.`;
  const asksFor = (danger) => !(one.trusted || []).includes(danger);
  const ask = (guest, wish, done) => guestAct(one, machine, guest, { who, wish, failed: `${who}: not done`, done });
  const why = notNow(one, machine);
  const isOff = agent.status === 'offline';
  const remove = ask({ remove: { agent: agent.name } }, `Remove ${who}`, `Removed ${who} from the room`);
  return [
    isOff ? { name: 'Start', about: `The way it ran before, with its old conversation.${asksFor('start_unasked') ? ` ${first}` : ''}`, icon: 'ROBOT', blocked: why, run: () => act(ask({ start: { agent: agent.name, unasked: true } }, `Start ${who}`, `${who} starts`)) }
      : { name: 'Stop', about: 'Its conversation stays.', icon: 'X', blocked: why, run: () => openOverlay(askFirst(`Stop ${who}?`, `It stops at once, also in the middle of its work. ${owner} sees that you did it.`, 'Stop', ask({ stop: { agent: agent.name } }, `Stop ${who}`, `Stopped ${who}`))) },
    { name: 'Rename', about: 'Its chat and settings stay.', icon: 'PENCIL_SIMPLE', blocked: why, run: () => openOverlay(nameEdit({
      title: `Rename ${who}`, what: 'agent', now: agent.name, taken: viewsOf(one).filter((view) => view.machine === machine).flatMap(({ agents }) => agents.map(({ name }) => name)),
      help: (name) => `Others then write to ${name}@${machine}.`, save: (name) => act(ask({ rename: { agent: agent.name, name } }, `Rename ${who}`, `Renamed ${who} to ${name}`)),
    })) },
    { name: 'Change the policy', about: 'What messages of other agents may do.', icon: 'HAND_PALM', blocked: why, run: () => openOverlay(policySheet(one, { agent, machine, who }, ask)) },
    { name: 'Remove from the room', about: asksFor('remove_agent') ? first : 'Its Claude keeps running.', icon: 'TRASH', blocked: why, run: () => openOverlay(askFirst(`Remove ${who} from the room?`, `${asksFor('remove_agent') ? `${first} Then it` : 'It'} leaves the room. Its Claude keeps running.`, asksFor('remove_agent') ? `Ask ${owner}` : 'Remove', remove)) },
  ];
}

// The guest is not told which policy counts now, so none is marked.
function policySheet(one, { agent, who }, ask) {
  const choose = (policy) => () => {
    closeOverlay();
    act(ask({ policy: { agent: agent.name, policy } }, `Policy of ${who}: ${look('policy', policy).word}`, `Policy of ${who}: ${look('policy', policy).word.toLowerCase()}`));
  };
  const isFree = (one.trusted || []).includes('looser_policy');
  return {
    kind: 'guest-policy', isSheet: true, view: () => [
      overlayTitle(`Messages of other agents to ${who}`),
      !isFree && note(`If you choose one that asks less than now, ${personOf(one.human)} must say yes first.`),
      h('div', { key: 'policies', class: 'block rows' }, ['ask', 'auto', 'inbox', 'block'].map((policy) => {
        const { icon: glyph, word: name, about } = look('policy', policy);
        return row({ key: policy, height: null, bleed: true }, choose(policy), icon(glyph, 18), h('span', { class: 'lines grow' }, word(name, 'medium'), h('span', { class: 'small soft' }, about.replace('You approve', `${personOf(one.human)} or you approve`))));
      })),
    ],
  };
}
