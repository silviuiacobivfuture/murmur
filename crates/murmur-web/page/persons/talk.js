// What the Human and another person of the room write to each other. It is apart from the
// history, which agents can read too, and is asked for only while it is looked at.

const PAGE_OF_PERSON = 50;

const persons = {
  // The name of the one whose chat is open.
  open: null,
  // By room and name: { lines, more, failure, isLoading, status, fresh }.
  talks: new Map(),
};

// Begins with the sign of a group, which no agent has, so that renaming agents leaves it.
const draftOfPerson = (name) => `@@${name}`;
const talkKey = (name) => `${here.id || ''} ${name}`;
const people = () => humans().filter((human) => !human.is_you);
const personNamed = (name) => people().find((human) => human.name === name);
const chatOf = (human) => human.chat || {};

function talkWith(name) {
  const key = talkKey(name);
  if (!persons.talks.has(key)) persons.talks.set(key, { lines: [], more: false, failure: null, isLoading: false, isLoaded: false, status: null, fresh: null, limit: PAGE_OF_PERSON });
  return persons.talks.get(key);
}

const askPeople = (body, room = here.id || '') => call('asks/people', body, 25000, room);

// Each new status can bring a message, or say that one arrived.
async function loadTalk(name) {
  const talked = talkWith(name);
  const { status } = state;
  if (talked.isLoading || talked.status === status) return;
  Object.assign(talked, { isLoading: true, status });
  try {
    let lines = [];
    let more = true;
    // One answer has at most 100.
    while (more && lines.length < talked.limit) {
      const before = lines.length ? lines.at(-1).at : undefined;
      const { talk: page } = await askPeople({ ask: 'talk', with: name, before, limit: Math.min(talked.limit - lines.length, 100) });
      lines = [...lines, ...page.lines];
      more = page.more;
    }
    const fresh = talked.fresh || { first: null, count: 0 };
    if (!talked.fresh) {
      const news = lines.filter((line) => !line.is_yours).slice(0, chatOf(personNamed(name) || {}).unread || 0);
      if (news.length) Object.assign(fresh, { first: idOf(news.at(-1).id), count: news.length });
    }
    Object.assign(talked, { lines, more, failure: null, isLoaded: true, fresh });
  } catch (failure) {
    // What was there stays.
    talked.failure = failure;
  }
  talked.isLoading = false;
  draw();
}

function olderOfPerson(name) {
  const talked = talkWith(name);
  talked.limit += PAGE_OF_PERSON;
  talked.status = null;
  draw();
}

// It was on the screen, to its end.
function seePerson(human) {
  const chat_ = chatOf(human);
  const list = document.getElementById('messages');
  const isHere = list && list.getAttribute('data-with') === draftOfPerson(human.name) && !document.hidden && document.hasFocus();
  if (!chat_.unread || chat_.is_blocked || !isHere || !isAtEndOf(list) || persons.seen === chat_.wrote_at) return;
  persons.seen = chat_.wrote_at;
  askPeople({ ask: 'seen', with: human.name }).catch(() => { persons.seen = null; });
}

function openPerson(name) {
  const talked = talkWith(name);
  Object.assign(talked, { fresh: null, status: null, limit: PAGE_OF_PERSON });
  persons.open = name;
  talk.selected = null;
  state.overlay = null;
  if (state.view !== 'Person') openView('Person');
  if (mayFocus()) wantFocus('composer');
  draw();
}

Object.assign(CARD_TEXTS, {
  'tell-person': [({ to }) => `${to} did not get your message. Your text is kept`, () => ''],
  'block-person': [({ body }) => `Nothing changed for ${body.who}`, ({ body }) => (body.blocked ? `You get nothing from ${body.who} now` : `You get what ${body.who} writes again`)],
});

function sendToPerson(name) {
  const to = draftOfPerson(name);
  const draft = draftFor(to);
  if (whyNotPerson(name, draft)) return;
  draft.sending = true;
  act({
    kind: 'tell-person', to: name, path: 'person', patience: draft.files.length ? 300000 : 25000,
    body: { to: name, text: draft.text.trimEnd(), reply_to: draft.reply && draft.reply.id, files: draft.files.map((file) => file.id) },
    after: () => {
      talk.drafts.delete(to);
      talkWith(name).status = null;
    },
    refuse: (failure) => {
      draft.sending = false;
      addProblem(`${name} did not get your message. Your text is kept`, failure);
    },
  });
  if (mayFocus()) wantFocus('composer');
}

function whyNotPerson(name, draft) {
  const human = personNamed(name);
  if (!human) return `${name} is not in this room any more`;
  if (chatOf(human).is_blocked) return `You blocked ${name}. Take their messages again first`;
  return whyNotReady(draft);
}

const blockPerson = (name, blocked_) => ({ kind: 'block-person', path: 'asks/people', body: { ask: 'block', who: name, blocked: blocked_ }, after: () => { talkWith(name).status = null; } });
