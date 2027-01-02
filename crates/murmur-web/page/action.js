// Things the Human asked for, and how their results are described.
//
// An action has a kind, what its texts need, and the request: a path and a body.

const MAX_PROBLEMS = 20;
const SHOWN_DONE = 4000;

// By kind of action, what failed and what was done. Views add theirs.
const CARD_TEXTS = {};

// The last result, and every error until it is dismissed.
// Warnings are in `warnings.js`, with those that are over.
const notices = { done: null, problems: [], warnings: [], over: new Set() };

// `open` is a place that belongs to it, see `goTo`.
function addDone(text, open = null) {
  notices.done = { text, open, at: now() };
  // It is shown only for a moment.
  setTimeout(draw, SHOWN_DONE + 50);
  say(text);
}

// What was not done, and why. Nothing is broken, so it goes away by itself.
function addNo(text) {
  addDone(text);
  notices.done.isNo = true;
}

function addProblem(title, failure, time) {
  const text = (problem) => [problem.title, problem.code, problem.message, problem.why].join('\n');
  const { code, message, why, fix } = failure;
  const problem = { title, code, message, why, fix, isPlain: Boolean(failure.isPlain), at: time || 0, room: here.id };
  const known = notices.problems.find((other) => text(other) === text(problem));
  // Every status repeats the ones that the server remembers.
  if (known && time && known.at >= time) return;
  // The same problem again says nothing new.
  notices.problems = [problem, ...notices.problems.filter((other) => other !== known)].slice(0, MAX_PROBLEMS);
  if (!known) say(title);
  // The line for problems is below an open dialog.
  if (state.overlay && !time) addNo(`${title}: ${clean(message || '')}`);
}

function dismissProblem(first = notices.problems[0]) {
  if (!first) return dismissWarnings();
  notices.problems = notices.problems.filter((other) => other !== first);
  if (first && first.at > seenUntil(first.room)) {
    prefs.seen[first.room || ''] = first.at;
    savePrefs();
  }
  return draw();
}

// What failed, as the start of the error.
function failedText(action) {
  if (Object.hasOwn(CARD_TEXTS, action.kind)) return CARD_TEXTS[action.kind][0](action);
  switch (action.kind) {
    case 'send': return `The message to ${action.to} was not sent. Your text is kept`;
    case 'decide': return `The message from ${action.change.from} was not answered`;
    case 'answer': return `${action.agent} did not get your answer. Your text is kept`;
    case 'update': return action.machine ? `${action.machine} was not asked to update` : 'The machines were not asked to update';
    case 'sending': return 'The way of sending is unchanged';
    case 'popups': return 'The notifications are unchanged';
    case 'restart': return `${action.agent} was not restarted`;
    case 'lead': return `${action.agent} did not become the lead`;
    case 'policy': return `The policy of ${action.change.whose} was not changed`;
    case 'dismiss': return `${action.change.agent} was not removed`;
    case 'rename': return `${action.from} was not renamed`;
    case 'share': return 'The files were not put on the clipboard';
    case 'resume': return 'The paste did not continue';
    case 'forget': return 'The interrupted paste is still kept';
    case 'page': return `The web page was not turned ${action.on ? 'on' : 'off'}`;
    case 'web': return action.failed;
    case 'revoke': return `${action.phone} is still signed in`;
    case 'remove': return `${action.machine} was not removed`;
    case 'net': return action.net.change === 'use' ? `${thisMachine()} did not switch to ${action.net.net}` : 'The trusted nets are unchanged';
    case 'space':
    case 'limits': return 'The storage limits are unchanged';
    case 'invite': return 'No invitation was created';
    case 'uninvite': return `The invitation for ${invited(action.human)} still works`;
    case 'accept': return `${thisMachine()} did not join the room`;
    case 'name': return 'Your name is unchanged';
    case 'exclude': return `${action.human} was not removed`;
    case 'unlock': return 'The page stays locked';
    default: return 'The PIN is unchanged';
  }
}

const PIN_DONE = { set: 'PIN set', change: 'PIN changed', forgot: 'PIN changed', remove: 'PIN removed' };

function doneText(action, reply) {
  const { change } = action;
  if (Object.hasOwn(CARD_TEXTS, action.kind)) return CARD_TEXTS[action.kind][1](action, reply);
  switch (action.kind) {
    case 'send': return sentText(action.to, reply);
    case 'decide': return `${change.allow ? 'Allowed' : 'Denied'} the message from ${change.from}`;
    case 'answer': return `Answered ${action.agent}`;
    case 'update': return `Asked ${action.machine || 'every machine'} to update`;
    case 'sending': return `Faster sending is ${action.body.fast ? 'on' : 'off'}`;
    case 'popups': return `Notifications: ${action.body.popups}`;
    case 'restart': return `Restarting ${action.agent}`;
    case 'lead': return `${action.agent} is the lead now`;
    case 'policy': {
      const word = change.policy ? look('policy', change.policy).word : 'inherited';
      return `Policy of ${change.whose}: ${word.toLowerCase()}`;
    }
    case 'dismiss': return `Removed ${change.agent} from the room`;
    case 'rename': return action.late ? `${action.from} will be renamed when ${action.late} is back` : `Renamed ${action.from} to ${action.to}`;
    case 'share': return `Put ${plural(action.count, 'file', 'files')} on the shared clipboard`;
    case 'resume': return 'The paste continues';
    case 'forget': return 'Gave up the interrupted paste';
    case 'page': return `The web page is ${action.on ? 'on' : 'off'}`;
    case 'web': return action.done;
    case 'revoke': return `${action.phone} is signed out`;
    case 'remove': return `Removed ${action.machine} from the room`;
    case 'net': return netDone(action.net);
    case 'space':
    case 'limits': return 'Storage limits changed';
    case 'invite': return `Invited ${invited(action.human)}`;
    case 'uninvite': return `The invitation for ${invited(action.human)} does not work any more`;
    case 'accept': return `${thisMachine()} is in the room ${reply.name} now`;
    case 'name': return `The others in this room see you as ${action.name} now`;
    case 'exclude': return `Removed ${action.human} from the room`;
    case 'unlock': return 'Unlocked';
    default: return PIN_DONE[action.pin];
  }
}

function sentText(to, messages) {
  if (!messages.length) return `Nobody received it: no agent is in ${to}`;
  const words = messages.map((sent) => look('delivery', deliveryOf({ state: sent.state, to: at(sent.to) })).word.toLowerCase());
  if (words.length === 1) return `To ${at(messages[0].to)}: ${words[0]}`;
  return `To ${to}: ${countBy(words).map(([word, count]) => `${count} ${word}`).join(', ')}`;
}

function countBy(values) {
  const counts = new Map();
  for (const value of values) counts.set(value, (counts.get(value) || 0) + 1);
  return [...counts];
}

// Tells screen readers what happened.
function say(text) {
  document.getElementById('said').textContent = clean(text);
}
