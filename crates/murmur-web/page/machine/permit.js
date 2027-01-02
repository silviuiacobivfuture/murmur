// The one yes with which the Human's other machines and this page may work on a machine.
// It has three parts, and each can be left out. It opens above another dialog, which
// comes back after the yes and after a cancel.

const PERMIT_PARTS = [['control', 'Change its settings'], ['starts', 'Start agents'], ['ssh', 'Open a terminal']];
const permitLabel = (part) => PERMIT_PARTS.find(([id]) => id === part)[1];
// Then the password of the room helps.
const WANTS_PASSWORD = ['proof.password', 'proof.paused', 'proof.wrong_password', 'control.password_needed'];
const askControl = (body) => call('asks/control', body, 80000);
const namesTogether = (names) => (names.length > 1 ? `${names.slice(0, -1).join(', ')} and ${names.at(-1)}` : names[0]);

// `parts` are chosen at the start; none given means all. `then` runs after the yes.
function permitSheet(machine, parts, then = null) {
  const sheet = {
    kind: 'permit', view: permitView, machine, onAll: false, parts: parts || PERMIT_PARTS.map(([id]) => id), anyFolder: false, password: '',
    needsPassword: false, known: null, lookFailure: null, asking: null, closed: [], failure: null, under: state.overlay, then,
  };
  loadPermits(sheet);
  const hasPin = state.status.pin_set;
  if (hasPin && !isLocked()) openOverlay(sheet);
  // Going back from the PIN leads where the Human was.
  else openOverlay({ ...pinPrompt(hasPin ? 'unlock' : 'set'), then: sheet, under: sheet.under });
}

async function loadPermits(sheet) {
  Object.assign(sheet, { known: null, lookFailure: null });
  try {
    sheet.known = (await askControl({ ask: 'permits' })).machines;
  } catch (failure) {
    sheet.lookFailure = failure;
  }
  draw();
}

const permitOf = (sheet, name, part) => {
  const there = (sheet.known || []).find(({ machine }) => machine === name);
  return there && there.parts.find((one) => one.part === part);
};
const isPermitted = (sheet, name, part) => (permitOf(sheet, name, part) || {}).allowed === 'yes';

// The words of murmur, with the machine and the folders that are chosen here.
function permitTerms(sheet, part) {
  const from = sheet.known.find(({ machine }) => machine === sheet.machine && permitOf(sheet, machine, part)) || sheet.known.find(({ machine }) => permitOf(sheet, machine, part));
  if (!from) return '';
  const own = permitOf(sheet, from.machine, part);
  const name = sheet.onAll ? 'each of them' : sheet.machine;
  const terms = own.terms.map((text) => text.split(` ${from.machine}`).join(` ${name}`));
  if (part === 'starts' && sheet.anyFolder) terms[1] = 'Agents can start in every folder of this computer.';
  return `${!sheet.onAll && isPermitted(sheet, sheet.machine, part) ? 'Allowed already. ' : ''}${terms.join(' ')}`;
}

async function sendPermit(sheet, names) {
  const { password, anyFolder, parts } = sheet;
  Object.assign(sheet, { closed: [], failure: null });
  for (const name of names) {
    sheet.asking = name;
    draw();
    try {
      const reply = await askControl({
        ask: 'permit', machine: name, allowed: true, parts, ...(anyFolder && { folders: { any: true, list: [] } }), ...(password && { password }),
      });
      for (const { part, problem } of reply.parts) if (problem) sheet.closed.push({ name, what: `“${permitLabel(part)}”`, failure: problem });
    } catch (failure) {
      const wants = WANTS_PASSWORD.includes(failure.code);
      if (failure.code === LOCKED) state.unlocked = false;
      if (wants || names.length === 1 || failure.code === LOCKED) {
        // One more try would only count. At first the password is asked for in place of an error.
        const isFirst = wants && !sheet.needsPassword && failure.code !== 'proof.wrong_password';
        Object.assign(sheet, { asking: null, password: '', failure: isFirst ? null : failure, needsPassword: sheet.needsPassword || wants });
        if (wants && state.overlay === sheet) wantFocus('permit-password');
        draw();
        return;
      }
      sheet.closed.push({ name, what: 'All of this', failure });
    }
  }
  Object.assign(sheet, { asking: null, password: '' });
  const open = names.filter((name) => !sheet.closed.some((one) => one.name === name));
  if (open.length > 0) addDone(`Your other machines can work on ${namesTogether(open)}`);
  if (sheet.closed.length > 0) loadPermits(sheet);
  else {
    if (state.overlay === sheet) state.overlay = sheet.under;
    if (sheet.then) sheet.then();
  }
  await load();
  draw();
}

function permitView(sheet) {
  const own = machines().filter((machine) => !machine.is_foreign);
  const names = sheet.onAll ? own.map(({ name }) => name) : [sheet.machine];
  const isNew = ({ name }) => !PERMIT_PARTS.some(([part]) => isPermitted(sheet, name, part));
  const asks = sheet.needsPassword || own.some((machine) => !machine.is_this && names.includes(machine.name) && isNew(machine));
  const isDone = !sheet.anyFolder && names.every((name) => sheet.parts.every((part) => isPermitted(sheet, name, part)));
  const reason = blocked() || (guest() && 'Only possible in a room of yours') || (sheet.asking && 'Wait a moment') || (!sheet.known && 'What it opens is not shown yet')
    || (!sheet.parts.length && 'Choose at least one part') || (isDone && 'All of this is allowed already') || (asks && !sheet.password && 'Enter your murmur password first') || null;
  sheet.submit = () => { if (!reason) sendPermit(sheet, names); };
  const set = (change) => {
    Object.assign(sheet, change);
    draw();
  };
  const toggle = (part) => {
    const parts = sheet.parts.includes(part) ? sheet.parts.filter((one) => one !== part) : [...sheet.parts, part];
    set({ parts, anyFolder: sheet.anyFolder && parts.includes('starts') });
  };
  const offer = ([part, label]) => h('label', { key: part, class: `offer ${sheet.parts.includes(part) ? 'chosen' : ''}` },
    h('input', { type: 'checkbox', id: `permit-${part}`, checked: sheet.parts.includes(part), disabled: Boolean(sheet.asking), onchange: () => toggle(part) }),
    h('span', { class: 'lines' }, h('span', { class: 'medium' }, label), h('span', { class: 'soft' }, permitTerms(sheet, part))));
  return [
    overlayTitle(sheet.onAll ? 'Allow your machines to work on each other?' : `Allow your other machines to work on ${sheet.machine}?`),
    h('div', { key: 'about', class: 'scroll ask-about' },
      own.length > 1 && segmented('Where', [[false, null, `Only ${sheet.machine}`], [true, null, 'All of your machines']], sheet.onAll, (onAll) => set({ onAll, failure: null })),
      sheet.lookFailure
        ? [h('div', { key: 'unread', role: 'alert' }, failureLines(sheet.lookFailure)), line(button('Try again', () => loadPermits(sheet), { id: 'permit-again' }))]
        : !sheet.known && note('Asking your machines'),
      sheet.known && h('div', { key: 'parts', class: 'lines', role: 'group', 'aria-label': 'What they may do' }, PERMIT_PARTS.map(offer)),
      sheet.parts.includes('starts') && [h('p', { key: 'where', class: 'medium' }, 'Where new agents can start'),
        segmented('Where new agents can start', [[false, null, 'Where they worked before'], [true, null, 'In every folder']], sheet.anyFolder, (anyFolder) => set({ anyFolder }))],
      asks && checkedField('permit-password', 'Murmur password', sheet.password, (value) => { sheet.password = value; },
        { type: 'password', autocomplete: 'off', help: 'Another machine wants it, because only you know it.' }),
      sheet.closed.map(({ name, what, failure }) => h('div', { key: `${name} ${what}`, class: 'lines', role: 'alert' },
        h('p', { class: 'medium warn' }, `${what} is not open on ${name}`), failureLines(failure))),
      sheet.failure && h('div', { key: 'failure', role: 'alert' }, failureLines(sheet.failure)),
      note('Each use needs the PIN. Whoever knows the PIN and has one of your machines can do all of this too.')),
    sheet.asking && note(`Asking ${sheet.asking}`),
    overlayButtons(button('Allow', sheet.submit, { id: 'permit-yes', look: 'primary', blocked: reason })),
  ];
}

// Once, when it is time. "Not now" ends the question for good.
function offerPart() {
  const { name } = (state.status.offers_permits && machines().find((machine) => machine.is_this)) || {};
  return name && block({ key: 'offer' }, h('p', { class: 'line medium' }, icon('LOCK_OPEN', 18, 'accent'), 'Work here from your other machines?'),
    note(`Your other machines and your phone can then set ${name}, start agents on it and open a terminal. You choose which of the three.`),
    h('div', { class: 'line wraps' }, button('Choose what they may do', () => openPermit(name), { id: 'offer-yes', look: 'primary', blocked: blocked() }),
      button('Not now', () => act({ kind: 'not-now', path: 'asks/control', body: { ask: 'not_now' } }), { id: 'offer-no', blocked: blocked() })));
}

// Once after an update: the yes for starts on this machine now also starts a lead.
function toldPart() {
  const { name } = (rolesNow().tells_starts && machines().find((machine) => machine.is_this)) || {};
  return name && block({ key: 'told' }, h('p', { class: 'line medium' }, icon('CROWN', 18, 'accent'), `murmur can start a lead on ${name} by itself`),
    note(`You allowed that a Claude may start on ${name}. With this version, the permission does more: if a room has no lead, murmur also starts one there. It uses your Claude plan. If you turn it off, you also cannot start agents there from your other machines.`),
    h('div', { class: 'line wraps' }, button('Keep', () => act({ kind: 'keep-starts', path: 'asks/start', body: { ask: 'keep' } }), { id: 'told-keep', look: 'primary', blocked: blocked() }),
      button('Turn off', () => allowStart(false), { id: 'told-off', blocked: blocked() })));
}

Object.assign(CARD_TEXTS, {
  'not-now': [() => 'The question stays', () => 'Not asked again. You find it on the page of the machine'],
  'keep-starts': [() => 'The question stays', () => 'The permission stays'],
});
