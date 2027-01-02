// An agent whose last turn did not end well goes on with one press. Nobody has to know
// what to write to it.

// How long murmur waits before it says that nothing happened.
const PATIENCE = 30000;
// By agent: when it was asked, and after which stop.
const askedOn = new Map();

const GO_ON = ['Go on', 'Go on where you stopped.'];
const GO_ON_SMALL = ['Go on in smaller steps', 'Go on where you stopped, in smaller steps.'];

function goOn(who, { at: stop }, text) {
  act({
    kind: 'go-on', who, path: 'send', body: { to: who, text, reply_to: null, files: [] },
    after: () => {
      askedOn.set(who, { stop, at: Date.now() });
      setTimeout(draw, PATIENCE + 50);
    },
  });
}

const showIts = (who) => withScript(agentScript, ({ showWindow }) => showWindow(who));

// What can be done about it: { says, buttons }, or null if it did not stop.
function goingOn(who) {
  const { machine, agent } = agentAt(who) || {};
  const stopped = agent && stoppedOf(machine, agent);
  if (!stopped) return null;
  const started = !machine.is_foreign && startsOf(machine).agents.find((one) => one.agent === agent.name);
  const its = started && !started.window && button('Show its window', () => showIts(who), { key: 'window', small: true, icon: 'DESKTOP', blocked: blocked(), 'aria-label': `Show the window of ${nameIn(who)}` });
  // Words do not help before somebody signed in.
  if (stopped.kind === 'authentication_failed') return { says: null, buttons: [its] };
  const asked = askedOn.get(who);
  const isAsked = asked && asked.stop === stopped.at;
  const isSending = isPending(({ kind, who: whom }) => kind === 'go-on' && whom === who);
  const isWaiting = isSending || (isAsked && Date.now() - asked.at < PATIENCE);
  const [label, text] = stopped.kind === 'max_output_tokens' ? GO_ON_SMALL : GO_ON;
  return {
    says: isAsked && !isWaiting ? `${nameIn(who)} did not go on. Look at its window.` : null,
    buttons: [isAsked && !isWaiting && its,
      button(isWaiting ? 'Asked it to go on' : label, () => goOn(who, stopped, text), { key: 'go', small: true, blocked: blocked() || (isWaiting && 'murmur waits for the agent') || null, 'aria-label': `${label}: ${nameIn(who)}` })],
  };
}

// In the chat of the agent, and beside its line in the Inbox.
function goOnPart(who) {
  const now = goingOn(who);
  if (!now || (!now.says && !now.buttons.some(Boolean))) return null;
  return h('div', { key: `go on ${who}`, class: 'line wraps go-on' }, now.says && h('span', { class: 'small soft', role: 'status' }, now.says), now.buttons);
}

CARD_TEXTS['go-on'] = [({ who }) => `${who} was not asked to go on`, ({ who }) => `Asked ${who} to go on`];
