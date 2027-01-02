// The way to the page on another machine, when this one does not answer or does
// not serve it any more. The browser opens this page from what it kept, so all
// of this also works if the computer is down from the start.
//
// For each machine that may serve the page, this device has a pass, which lets
// it in there once.

const PLACES = 'murmur-places';
// What `call` says of a machine that only leads to another one.
const MOVED = 'page.elsewhere';
// The daemon renews a pass after 10 days. A machine that nobody saw for this
// long is forgotten.
const FORGET_AFTER = 90 * 24 * 3600 * 1000;
const MAX_PLACES = 8;
const PROBE_PATIENCE = 5000;
// Long enough to see what happens.
const LEAD_AFTER = 800;
// What goes along in the address. Browsers take much more.
const MAX_ALONG = 32000;
// A computer that sleeps does not refuse a connection, it only stays silent.
const SILENT_AFTER = 4000;

const places = {
  // The name of the machine that this page is from.
  here: null,
  // { machine, url, code, mark, seal, used, at }, the one to try first at the start.
  // A used one is replaced as soon as possible.
  list: [],
  // For which machines passes were asked for since the page was opened.
  known: null,
  // Where this device goes now: { place, isGood, why }.
  found: null,
  // The page is on another machine, says this one: { machine, url, why, fix }.
  moved: null,
  seeking: false,
  // Machines that did not answer when the Human wanted to go there.
  silent: new Set(),
  leaving: false,
};

const isPlace = (place) => Boolean(place) && isPageUrl(place.url) && /^[0-9a-f]{64}$/.test(place.mark)
  && /^[0-9a-f]{64}$/.test(place.seal)
  && /^[0-9a-f]{64}$/.test(place.code) && isLabel(place.machine) && place.at > Date.now() - FORGET_AFTER;
// Whatever is kept or received becomes an address that the browser opens.
const isPageUrl = (url) => /^https?:\/\/[0-9a-zA-Z.:[\]-]+\/$/.test(url);

function recallPlaces() {
  try {
    const kept = JSON.parse(localStorage.getItem(PLACES)) || {};
    if (isLabel(kept.here)) places.here = kept.here;
    places.list = (Array.isArray(kept.list) ? kept.list : []).filter(isPlace);
  } catch {
    // Damaged, or storage is not allowed.
  }
}

function keepPlaces() {
  try {
    localStorage.setItem(PLACES, JSON.stringify({ here: places.here, list: places.list }));
  } catch {
    // They still work until the page is closed.
  }
}

function forgetPlaces() {
  Object.assign(places, { list: [], known: null, found: null, moved: null });
  try {
    localStorage.removeItem(PLACES);
  } catch {
    // Then nothing was kept either.
  }
}

const pageFacts = (machine) => (machine.facts && machine.facts.roles) || {};
// The Human's other machines whose page could start, with its address there.
const otherPages = () => machines()
  .filter((machine) => !machine.is_this && !machine.is_foreign && pageFacts(machine).able && isPageUrl(pageFacts(machine).page_url))
  .map((machine) => ({ machine: machine.name, url: pageFacts(machine).page_url }));

// Gets passes whenever other machines may serve the page than before, and once
// each time the page is opened.
function tendPlaces() {
  const own = machines().find((machine) => machine.is_this);
  if (own && own.name !== places.here) {
    places.here = own.name;
    keepPlaces();
  }
  Object.assign(places, { found: null, moved: null });
  places.silent.clear();
  const known = JSON.stringify(otherPages());
  if (known === places.known) return;
  places.known = known;
  askForPasses().catch(() => { places.known = null; });
}

async function askForPasses() {
  // Another tab may have newer ones, which replaced those of this one.
  recallPlaces();
  const held = places.list.filter((place) => !place.used).map(({ mark }) => mark);
  const passes = await call('passes', { held }, 15000, '');
  if (state.phase === 'outside' || !Array.isArray(passes)) return;
  const at = Date.now();
  const fresh = passes.map(({ machine, url, code, mark, seal }) => {
    const old = places.list.find((place) => place.mark === mark);
    return code ? { machine, url, code, mark, seal, used: false, at } : { ...old, machine, url, seal };
  }).filter(isPlace);
  // Machines of which nothing is known at the moment stay.
  const isGiven = (place) => fresh.some(({ machine, url }) => machine === place.machine || url === place.url);
  places.list = [...fresh, ...places.list.filter((place) => !isGiven(place))].slice(0, MAX_PLACES);
  keepPlaces();
}

// Whether the page is served there now. Only half of the pass's mark is told,
// which opens nothing. Only a machine of the Human that has this very address can
// answer with the seal, so the code never goes to somebody who has it by now.
async function probe(place) {
  const options = { credentials: 'omit', cache: 'no-store' };
  if (AbortSignal.timeout) options.signal = AbortSignal.timeout(PROBE_PATIENCE);
  try {
    const response = await fetch(`${place.url}api/here?pass=${place.mark.slice(0, 32)}`, options);
    const { seal, good } = JSON.parse(await response.text());
    return response.ok && seal === place.seal ? { place, isGood: good === true } : null;
  } catch {
    return null;
  }
}

// Looks for a machine that serves the page, while this one does not.
async function seek() {
  if (places.seeking || places.found || places.leaving || document.hidden || state.turnedOff) return;
  if (state.phase === 'outside' || isOnline() || !places.list.length) return;
  places.seeking = true;
  recallPlaces();
  const answers = await Promise.all(places.list.map(probe));
  places.seeking = false;
  const found = answers.find(Boolean);
  if (!found || isOnline() || state.phase === 'outside') return;
  // It may still be silent, and not known to be gone.
  if (state.connection !== 'offline') Object.assign(state, { connection: 'offline', offline: OFFLINE });
  leadTo(found);
}

function leadTo(mine) {
  places.found = mine;
  draw();
  // What cannot go along stays until the Human decides.
  setTimeout(() => {
    if (places.found === mine && !isOnline() && !document.hidden && !leavesBehind(mine)) goToPlace(mine);
    else if (places.found === mine && document.hidden) places.found = null;
  }, LEAD_AFTER);
}

// What goes along: the place on the screen, and for each room the texts that were not
// sent and up to when it was read. Only with a pass, so it reaches no other machine.
function along() {
  noteSeen();
  const place = noted ? JSON.parse(noted) : null;
  const some = (one) => Object.keys(one.drafts || {}).length || Object.keys(one.read || {}).length;
  const all = Object.fromEntries(Object.entries(kept.rooms).filter(([, one]) => some(one)));
  const draft = unaddressed.draft;
  const free = draft && !draft.files.length ? draft.text : '';
  if (!place && !free && !Object.keys(all).length) return '';
  const packed = (what) => encodeURIComponent(JSON.stringify(what));
  const whole = packed({ place, rooms: all, free });
  if (whole.length <= MAX_ALONG) return whole;
  const unread = Object.fromEntries(Object.entries(all).map(([id, { drafts }]) => [id, { drafts }]));
  const less = packed({ place, rooms: unread, free });
  return less.length <= MAX_ALONG ? less : null;
}

// Files, changed messages and half an answer cannot go along.
function leavesBehind({ isGood }) {
  const free = unaddressed.draft && !isEmptyDraft(unaddressed.draft) && !unaddressed.draft.files.length ? 1 : 0;
  if (unsentDrafts(true) > free) return true;
  return unsentDrafts() > 0 && (!isGood || along() === null);
}

// Puts what came along in its place. It came from a page of the Human, which had a pass.
function unpack(text) {
  try {
    const { place, rooms: all, free } = JSON.parse(text);
    // An open page stays where it is.
    if (place && typeof place === 'object' && !state.status) {
      sessionStorage.setItem(REMEMBERED, JSON.stringify(place));
      recallPlace();
    }
    for (const [id, one] of Object.entries(all || {})) {
      if (!/^[0-9a-f]{32}$/.test(id) || !one) continue;
      const own = kept.rooms[id] || { since: now(), read: {}, drafts: {} };
      const read = Object.entries(one.read || {}).filter(([who, at]) => Number.isFinite(at) && !(own.read[who] > at));
      const drafts = Object.entries(one.drafts || {}).filter(([who, draft]) => typeof draft === 'string' && !own.drafts[who]);
      kept.rooms[id] = { ...own, read: { ...own.read, ...Object.fromEntries(read) }, drafts: { ...own.drafts, ...Object.fromEntries(drafts) } };
    }
    if (typeof free === 'string' && free && !unaddressed.draft) unaddressed.draft = { ...newDraft(), text: free };
    talk.isRestored = false;
  } catch {
    // Damaged. What was written is still kept by the browser for the page it came from.
  }
}

// The Human wants to go there now. If they insist although it did not answer,
// they get there without the code: nobody knows whose machine it is.
async function tryPlace(place) {
  const found = await probe(place);
  if (found || places.silent.has(place.machine)) goToPlace(found || { place, isGood: false });
  else {
    places.silent.add(place.machine);
    draw();
  }
}

function goToPlace({ place, isGood }) {
  if (places.leaving) return;
  const parts = [];
  if (isGood) {
    parts.push(`pass=${place.code}`);
    const more = along();
    if (more) parts.push(`with=${more}`);
    place.used = true;
    keepPlaces();
  }
  if (places.here) parts.push(`${places.moved ? 'moved' : 'away'}=${places.here}`);
  places.leaving = true;
  // If the way is blocked after all, the button works again.
  setTimeout(() => { places.leaving = false; places.found = null; draw(); }, 8000);
  // The dead page does not stay in the history.
  location.replace(`${place.url}#${parts.join('&')}`);
}

// This machine says that another one serves the page. It still gives passes.
async function follow({ machine, url, why, fix }) {
  places.moved = { machine, url, why, fix };
  const isKnown = () => places.list.some((place) => place.machine === machine && !place.used);
  if (!isKnown() && state.phase !== 'outside') await askForPasses().catch(() => {});
  // Nobody is signed in here, so there is nothing to take along.
  if (!places.list.length && isPageUrl(url)) location.replace(url);
  else seek();
}

// Says in place of the usual error what this device does about it.
// What is told of it on the one line above the views, and all of it behind that.
function awayLine() {
  const all = awayNotice();
  return all && ['PLUGS', 'warn', all.getAttribute('aria-label'), () => openOverlay({ kind: 'problem', view: () => state.connection === 'offline' && [overlayTitle('Another machine'), awayNotice()] }), 'Look at it'];
}

function awayNotice() {
  if (state.turnedOff || !(places.list.length || places.moved)) return null;
  // It does answer, with something else to say.
  if (state.offline !== OFFLINE && !places.moved) return null;
  const { found, moved } = places;
  const here = places.here || 'The computer';
  const goes = found && found.place.machine;
  const isSilent = ({ machine }) => !goes && places.silent.has(machine);
  const open = (place) => button(`Open ${place.machine}${isSilent(place) ? ' anyway' : ''}`, () => (found ? goToPlace(found) : tryPlace(place)),
    { key: place.machine, look: found ? 'primary' : '' });
  const others = places.list.filter((place) => !found || place === found.place);
  const title = moved ? (moved.machine ? `${goes || moved.machine} serves the page now` : 'No machine serves the page now') : `${here} does not answer.${goes ? ` ${goes} serves the page now` : ''}`;
  let about = 'Another one of your machines takes the page over in about 10 seconds. This page finds it and goes there by itself.';
  if (found) about = leavesBehind(found) ? 'Something that you wrote or chose here is not sent yet, and cannot go along.' : unsentDrafts() ? 'It opens now, with what you wrote.' : 'It opens now.';
  else if (moved && moved.machine) about = 'This page goes there by itself as soon as it answers.';
  else if (moved) about = `${sentence(oneLine(moved.why, 300))}. This page goes on by itself once a machine serves it.`;
  const silent = others.filter(isSilent).map(({ machine }) => machine);
  return h('section', { key: 'away', class: 'notice warn', role: 'status', 'aria-label': title },
    h('div', { class: 'line' }, icon(goes ? 'ARROWS_DOWN_UP' : 'PLUGS', 18, 'warn'), h('h2', { class: 'strong' }, title)),
    note(about),
    !goes && state.status && note('Until then you see the last known state. Unsent text is kept.'),
    silent.length > 0 && note(`${silent.join(' and ')} did not answer either.`),
    !goes && !moved && note('If no machine answers for longer, check that Tailscale is connected on this device.'),
    h('div', { class: 'line wraps' }, others.map(open),
      moved && !others.length && isPageUrl(moved.url) && button(`Open ${moved.machine}`, () => location.replace(moved.url), { look: 'primary' }),
      !goes && button('Try now', retryNow)));
}

// All addresses of the page, for a browser that did not keep it.
function addressLines() {
  const pages = ((pageNow() || {}).machines || []).filter(({ url }) => url && isPageUrl(url)).map(({ name, url }) => ({ machine: name, url }));
  if (!pages.length) return null;
  return [
    word('Addresses of the page', 'medium'),
    note('Each leads to the machine that serves the page. If a browser shows only its own error, that machine is off. Then open another address.'),
    pages.map(({ machine, url }) => h('div', { key: machine, class: 'line' }, icon('DESKTOP', 18),
      grow(word(machine), faint(url)),
      button('Copy', () => copyText(url, `Copied the address of ${machine}`), { icon: 'COPY', small: true, 'aria-label': `Copy the address of ${machine}` }))),
  ];
}

// How this device got here: { code, why, from }.
const arrival = { code: null, along: null, why: null, from: null };
const ARRIVED = /^#(?:pass=([0-9a-f]{64}))?(?:&with=([^&]*))?&?(?:(away|moved)=([a-z0-9-]{1,63}))?$/;

// Takes the pass out of the address at once, so it does not stay in the history.
function takePass() {
  const [all, code, more, why, from] = ARRIVED.exec(location.hash) || [];
  if (!all || all === '#') return false;
  let text = null;
  try {
    text = more ? decodeURIComponent(more) : null;
  } catch {
    // Cut off on the way.
  }
  Object.assign(arrival, { code: code || arrival.code, along: code ? text : arrival.along, why, from });
  history.replaceState(null, '', '/');
  return true;
}

// Uses the pass. Without a connection it is kept for the next attempt.
async function arrive() {
  const { code } = arrival;
  if (!code) return;
  try {
    await call('enter', { pass: code }, 25000, '');
    welcome.failure = null;
    // Only now: a link of somebody else has no pass, and puts nothing here.
    if (arrival.along) unpack(arrival.along);
  } catch (failure) {
    if (failure === OFFLINE) return;
    // This device may have been let in here before, so this need not matter.
    welcome.failure = failure;
  }
  if (arrival.code === code) Object.assign(arrival, { code: null, along: null });
}

function tellArrival() {
  const { why, from } = arrival;
  if (!why || !state.status) return;
  const own = thisMachine();
  addDone(why === 'away' ? `${from} does not answer. ${own} serves the page now` : `The page moved from ${from} to ${own}`);
  Object.assign(arrival, { why: null, from: null });
}

// The browser opens this page without asking for a newer one. So the first answer
// of the computer tells whether it is old. It is loaded again only once.
let isVersionKnown = false;
function checkVersion(response) {
  const newest = response.headers && response.headers.get('x-murmur-page');
  if (isVersionKnown || !newest) return;
  isVersionKnown = true;
  const [, own] = /v=([0-9a-f]+)$/.exec(document.querySelector('script[src]').src) || [];
  try {
    if (own === newest || sessionStorage.getItem('murmur-page') === newest) return;
    sessionStorage.setItem('murmur-page', newest);
  } catch {
    // It could go on forever without that.
    return;
  }
  location.reload();
}
