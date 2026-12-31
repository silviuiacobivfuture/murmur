// Sorts the history into conversations and clipboard items.

// A message to a group is stored once for each agent in it. Copies written this
// close together are shown as one message.
const SAME_SEND = 2000;

const sorted = {
  version: -1,
  // Most recent first: who it is with, and its entries, oldest first.
  threads: [],
  byName: new Map(),
  // Messages of the Human that an agent answered.
  answered: new Set(),
  // Newest first.
  clips: [],
};

const messageOf = (item) => item.event.message || null;

function sortThreads(again) {
  if (sorted.version === log.version && !again) return;
  sorted.version = log.version;
  sorted.clips = log.sorted.filter((item) => item.event.clip_text !== undefined || item.event.clip_files).reverse();
  sorted.byName = new Map();
  sorted.answered = new Set();
  for (const stored of log.sorted) {
    const item = asMessage(stored);
    const message = messageOf(item);
    if (message) sortMessage(item, message);
  }
  sorted.threads = [...sorted.byName].map(([who, entries]) => ({ who, entries }));
  const last = (thread) => thread.entries.at(-1).item.timestamp;
  sorted.threads.sort((a, b) => earlier(last(b), last(a)) || (a.who < b.who ? -1 : 1));
}

function sortMessage(item, message) {
  const to = receiverOf(message);
  const copy = { key: item.key, to, state: item.state, taken: item.taken_back };
  if (message.reply_to && message.from !== 'user') sorted.answered.add(idOf(message.reply_to));
  const entry = { key: item.key, item, message, copies: [copy] };
  if (message.team) {
    const last = entriesWith(`@${message.team}`).at(-1);
    if (last && isSameSend(last, item, message, to)) last.copies.push(copy);
    // Its own list of copies, because those of a group are together.
    else entriesWith(`@${message.team}`).push({ ...entry, copies: [copy] });
  }
  const author = authorOf(item, message);
  if (author && author !== to) entriesWith(author).push(entry);
  entriesWith(to).push(entry);
}

function entriesWith(who) {
  if (!sorted.byName.has(who)) sorted.byName.set(who, []);
  return sorted.byName.get(who);
}

// What an agent tells or asks the Human is shown like any message of that agent.
function asMessage(item) {
  // A message to a subagent belongs to the conversation with its agent.
  const aside = item.event.to_subagent;
  if (aside) return { ...item, event: { message: { ...aside.message, subagent: whichSubagent(aside.subagent) } } };
  const { question } = item.event;
  const answer = question ? { ...question, team: null, to: null } : item.event.answer;
  if (!answer) return item;
  const message = {
    from: { agent: answer.from },
    // Its own address, so that it appears only in its own conversation.
    to: { agent: answer.from, machine: item.machine },
    machine: item.id.author,
    team: answer.team,
    text: answer.text,
    attachments: [],
    reply_to: answer.to,
    hops: 0,
  };
  return { ...item, event: { message } };
}

function whichSubagent(text) {
  let read = {};
  try {
    read = JSON.parse(text) || {};
  } catch {
    // Written by a later version.
  }
  return { id: String(read.id || ''), kind: String(read.kind || ''), task: String(read.task || '') };
}

function isSameSend(last, item, message, to) {
  const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
  return item.timestamp.millis - last.item.timestamp.millis <= SAME_SEND
    && same(last.item.id.author, item.id.author)
    // A second message with the same text goes to somebody it already reached.
    && last.copies.every((copy) => copy.to !== to)
    && last.message.text === message.text
    && same(last.message.from, message.from)
    && same(last.message.attachments, message.attachments)
    && same(last.message.reply_to, message.reply_to);
}
