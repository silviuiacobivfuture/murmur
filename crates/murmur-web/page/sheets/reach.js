// Whether a phone of the Human can open the page now, as the machine that serves
// this page learns it from its tailnet. The words are those of
// crates/murmur-proto/src/reach.rs: tests/reach.mjs compares them.

const NO_PHONE = 'No phone of yours is in the tailnet.';
const NO_PHONE_FIX = 'Install the Tailscale app on the phone and sign in with the same user as on this machine.';
const CANNOT_TELL = 'murmur cannot tell if your phone is connected. The tailnet does not say which devices are yours.';
const CANNOT_TELL_FIX = 'The phone needs the Tailscale app, switched on, in the same tailnet as this machine.';
const AWAY_FIX = 'Open the Tailscale app on it and switch it on. Then load the page again.';
const IDLE_FIX = 'Open the address on it. If it does not load, switch Tailscale off and on again on the phone.';
const KEEP_IOS = 'So that it stays connected: in the Tailscale app, tap your picture and turn on VPN On Demand.';
const KEEP_ANDROID = 'So that it stays connected: in the settings of Android, turn on Always-on VPN for Tailscale.';

// The machine that serves the page, if it is not the one of this status.
function pageMachine({ web, roles, machines }) {
  const url = !web && roles && roles.page_url;
  const serves = (machine) => !machine.is_this && machine.facts && machine.facts.roles && machine.facts.roles.page_url === url;
  return url ? (machines || []).find(serves) : null;
}

function phoneLine({ name, system, state, since }) {
  if (state === 'opened') return { tone: 'good', text: since ? `${name} opened the page ${span(since)} ago.` : `${name} opened the page.` };
  if (state === 'idle') return { tone: 'plain', text: `${name} is connected to your tailnet. It has not opened the page yet.`, fix: IDLE_FIX };
  if (state === 'connected') return { tone: 'good', text: `${name} is connected to your tailnet. The page can open on it.` };
  return {
    tone: 'warn',
    text: `${name} is not connected to your tailnet, so the page cannot open on it.${since ? ` It was connected ${span(since)} ago.` : ''}`,
    fix: AWAY_FIX,
    // Only for a phone that was connected before: it knows the app already.
    keep: since ? { ios: KEEP_IOS, android: KEEP_ANDROID }[system] : null,
  };
}

function pageLine(page, there) {
  if (page === 'silent') {
    return { tone: 'bad', text: `This machine gets no answer from the page on ${there}.`, fix: `Make sure that ${there} is on, and that its firewall lets in TCP port 47801 from the tailnet.` };
  }
  if (page === 'closed') return { tone: 'bad', text: `The page does not run on ${there} at the moment.`, fix: `Run \`murmur fix\` on ${there}.` };
  return { tone: 'good', text: `This machine can open the page on ${there} over the tailnet.` };
}

// Empty if the machine did not look yet, or is too old to.
function reachLines(status) {
  const { reach } = status;
  if (!reach) return [];
  const machine = pageMachine(status);
  const lines = reach.page ? [pageLine(reach.page, machine ? machine.name : 'the machine that serves it')] : [];
  if (!reach.phones) return [...lines, { tone: 'plain', text: CANNOT_TELL, fix: CANNOT_TELL_FIX }];
  if (!reach.phones.length) lines.push({ tone: 'warn', text: NO_PHONE, fix: NO_PHONE_FIX });
  return [...lines, ...reach.phones.map(phoneLine)];
}

const REACH_ICON = { good: 'CHECK_CIRCLE', plain: 'DEVICE_MOBILE', warn: 'WIFI_SLASH', bad: 'X_CIRCLE' };

// One line for each thing, with the way out below it.
const reachView = (status) => reachLines(status).map(({ tone, text, fix, keep }, index) => h('div', { key: `reach${index}`, class: 'reach' },
  icon(REACH_ICON[tone], 18, tone),
  h('div', { class: 'grow' }, h('p', { class: tone === 'good' || tone === 'plain' ? '' : 'medium' }, text), fix && note(fix), keep && note(keep))));

// What is shown may be old if nothing happened in the room. Looking at it asks
// once more, and no more often than this.
const REACH_OLD = 10000;
let reachAsked = 0;
function renewReach({ reach }) {
  if (!reach || now() - Math.max(reach.at || 0, reachAsked) < REACH_OLD) return;
  reachAsked = now();
  load();
}
