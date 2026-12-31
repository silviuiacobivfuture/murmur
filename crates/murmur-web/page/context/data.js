// The texts that tell agents how to work: what is known of each, and what the Human
// writes. What is not saved stays until this page closes, also when they look
// elsewhere meanwhile.

const MOST_LETTERS = 4000;
const MOST_NOTE = 500;
const MOST_WISH = 2000;
const MOST_TURNS = 10;
// As in murmur-proto: how much all texts of an agent can take together.
const MOST_TOGETHER = 9000;
const HELP_WAIT = 250000;
const TEXT_FRESH = 15000;

// The text that is shown, and all that were opened, each by its room and place.
const texts = { of: 'global', all: new Map(), proposals: [], busy: false };

const keyOfText = (of) => (of.agent ? at(of.agent) : of);
const isOfAgent = (of) => Boolean(of.agent);
const lettersOf = (text) => [...text].length;

function docOf(of = texts.of) {
  const key = `${here.id} ${keyOfText(of)}`;
  if (!texts.all.has(key)) {
    texts.all.set(key, {
      key, of, info: null, failure: null, isBusy: false, at: 0,
      // What is written and not saved, and the version that it began with.
      draft: null, over: '', tab: 'text', isPreview: false,
      // Whose view of all texts is shown, and what that one gets.
      reader: null, read: null, open: null,
      version: null,
      help: { wish: '', facts: true, folder: false, turns: [], text: null, note: '', machine: '', id: null, failure: null },
      wish: { way: 'add', text: '', why: '' },
    });
  }
  return texts.all.get(key);
}

const nowOf = (doc) => (doc.info && doc.info.versions[0]) || { id: '', text: '' };
const shownText = (doc) => (doc.draft === null ? nowOf(doc).text : doc.draft);
const isUnsaved = (doc) => doc.draft !== null && doc.draft !== nowOf(doc).text;
// Somebody else saved another text since this one was begun.
const isBehind = (doc) => isUnsaved(doc) && doc.over !== nowOf(doc).id;
const mostOf = (doc) => (doc.info && doc.info.most) || MOST_LETTERS;

// What the text is called, alone and in a sentence.
function titleOfText(of) {
  if (of === 'global') return 'Text for all agents';
  if (of === 'room') return `Text for ${state.status.room}`;
  return `Text for ${titleOf(at(of.agent))}`;
}
const layerOf = (of) => (of === 'global' ? 'global' : of === 'room' ? 'room' : 'agent');
const askText = (body, patience) => call('asks/context', body, patience);

function edit(doc, text) {
  if (doc.draft === null) doc.over = nowOf(doc).id;
  doc.draft = text === nowOf(doc).text && !isBehind(doc) ? null : text;
  draw();
}

async function readText(doc = docOf()) {
  if (doc.isBusy) return;
  const { id } = here;
  Object.assign(doc, { isBusy: true, at: Date.now() });
  try {
    const info = await askText({ ask: 'show', of: doc.of });
    const { proposals } = await askText({ ask: 'proposals' });
    Object.assign(doc, { info, failure: null });
    if (id === here.id) texts.proposals = proposals;
    if (!isUnsaved(doc)) doc.draft = null;
  } catch (failure) {
    // What is known stays while the computer cannot be reached.
    if (!doc.info || failure !== OFFLINE) doc.failure = failure;
  }
  doc.isBusy = false;
  if (doc.tab === 'counts') readWhole(doc);
  draw();
}

// What one agent gets of all texts, as its Claude reads it.
async function readWhole(doc) {
  const who = readerOf(doc);
  if (!who) return;
  let read;
  try {
    read = await askText({ ask: 'as_read', agent: address(who) });
  } catch (failure) {
    read = { failure };
  }
  if (readerOf(doc) === who) doc.read = { who, ...read };
  draw();
}

const ownAgents = () => machines().filter(({ is_foreign: isForeign }) => !isForeign).flatMap((machine) => machine.agents.map((agent) => ({ who: `${agent.name}@${machine.name}`, machine, agent })));

function readerOf(doc) {
  if (isOfAgent(doc.of)) return at(doc.of.agent);
  const all = ownAgents().map(({ who }) => who);
  return all.includes(doc.reader) ? doc.reader : all[0] || null;
}

// Who hears of a change now, and who only once it starts.
function reachedAgents(of) {
  const all = ownAgents().filter(({ who }) => !isOfAgent(of) || who === at(of.agent));
  const isOpen = ({ machine, agent }) => machine.online && agent.status !== 'offline';
  return [all.filter(isOpen), all.filter((one) => !isOpen(one))];
}

function whenItCounts(of) {
  const [open, away] = reachedAgents(of);
  if (isOfAgent(of)) return open.length ? 'The agent hears it on its next turn.' : 'The agent gets it at its next start.';
  const parts = [open.length > 0 && `${plural(open.length, 'agent hears', 'agents hear')} it on the next turn.`,
    away.length > 0 && `${plural(away.length, 'agent gets', 'agents get')} it at the next start.`].filter(Boolean);
  return parts.join(' ') || 'Each new agent gets it at its start.';
}

// Opens a text, at one of its parts if that is named.
function openContext(of, tab = null) {
  texts.of = of;
  const doc = docOf(of);
  const isOwn = !isOfAgent(of) || !(agentAt(at(of.agent)) || { machine: {} }).machine.is_foreign;
  doc.tab = tab || (isOwn ? doc.tab : 'text');
  Object.assign(doc, { version: null });
  openView('Text');
  readText(doc);
}

// Reads again now and then while somebody looks.
function tendText(doc) {
  if (isOnline() && !doc.isBusy && Date.now() - doc.at > TEXT_FRESH) setTimeout(() => readText(doc));
}
