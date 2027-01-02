// What a daemon tells by itself. Most of it is a fault: something did not work. A warning is
// about a machine that still works, and it ends by itself when the machine is well again.

// The codes that are warnings, with their kind in the facts of a machine. All others are faults.
const MACHINE_WARNINGS = { 'machine.disk_full': 'disk_full', 'machine.memory_short': 'memory_short', 'machine.too_hot': 'too_hot', 'machine.no_notices': 'no_notices' };
const isWarning = ({ code }) => Object.hasOwn(MACHINE_WARNINGS, code);

const sentence = (text) => text && text[0].toUpperCase() + text.slice(1);
// The place in `prefs.seen`. Who dismisses a warning has not seen an older fault.
const seenWarnings = (room = here.id) => `${room || ''} warnings`;

function takeProblem(problem) {
  if (isWarning(problem)) takeWarning(problem);
  else if (problem.at > seenUntil()) addProblem(sentence(problem.message || problem.why || problem.code), { ...problem, isPlain: true }, problem.at);
}

// One for each thing that a machine warns of, with the newest text. Only a temperature is
// another one each time.
function takeWarning({ code, message, fix, at }) {
  const key = `${code} ${message.split(' is too hot')[0]}`;
  const known = notices.warnings.find((one) => one.key === key && one.room === here.id);
  if (at <= seenUntil(seenWarnings()) || notices.over.has(`${key} ${at}`) || (known && known.at >= at)) return;
  const warning = { key, code, message, title: sentence(message), fix, at, room: here.id, wasThere: false };
  notices.warnings = [warning, ...notices.warnings.filter((one) => one !== known)].slice(0, MAX_PROBLEMS);
  if (!known) say(warning.title);
}

// The daemon names the machine only in the sentence.
const ABOUT = {
  disk_full: (text, name) => text.endsWith(` on ${name} is almost full`),
  too_hot: (text, name) => text.includes(` of ${name} is too hot`),
  memory_short: (text, name) => text.startsWith(`${name} has `),
  no_notices: (text, name) => text.startsWith(`${name} cannot `),
};
const warnedOf = ({ code, message }) => machines().find(({ name }) => ABOUT[MACHINE_WARNINGS[code]](message, name));

function isStillSo({ code, message }, { facts }) {
  const text = message.toLowerCase();
  const isAbout = (about) => ({
    disk_full: text.startsWith(`the disk ${about} on `), too_hot: text.startsWith(`the ${about} of `) || text.startsWith(`a part (${about})`), memory_short: true, no_notices: true,
  }[MACHINE_WARNINGS[code]]);
  return (facts.warnings || []).some(({ kind, about }) => kind === MACHINE_WARNINGS[code] && (!about || isAbout(about.toLowerCase())));
}

// The facts of a machine can come a little after its warning.
function endWarnings() {
  const stays = (one) => {
    const machine = one.room === here.id && warnedOf(one);
    if (!machine || !machine.facts) return true;
    const isNow = isStillSo(one, machine);
    one.wasThere ||= isNow;
    if (isNow || (!one.wasThere && now() - one.at < MINUTE)) return true;
    notices.over.add(`${one.key} ${one.at}`);
    return false;
  };
  notices.warnings = notices.warnings.filter(stays);
}

function dismissWarnings() {
  for (const { room, at } of notices.warnings) prefs.seen[seenWarnings(room)] = Math.max(at, seenUntil(seenWarnings(room)));
  savePrefs();
  notices.warnings = [];
  draw();
}

const showWarned = (warning) => openMachine((warnedOf(warning) || {}).name);

// Below the line of what is wrong, since a warning can wait. Several are one group.
function warningLine() {
  const [first, ...more] = notices.warnings;
  if (!first) return null;
  const close = iconButton('X', more.length ? 'Dismiss the warnings' : 'Dismiss the warning', dismissWarnings);
  if (!more.length) {
    return h('div', { key: 'warnings', class: 'warnings line', role: 'group', 'aria-label': 'Warning' }, icon('WARNING', 18, 'warn'),
      h('div', { class: 'line wraps grow' }, h('div', { class: 'lines grow' }, h('p', { class: 'medium' }, first.title), h('p', { class: 'small soft' }, withCode(sentence(first.fix)))),
        button('Show the machine', () => showWarned(first), { small: true }), button('See the log', () => openLog('machines'), { small: true })), close);
  }
  const open = Boolean(notices.isOpen);
  return h('div', { key: 'warnings', class: 'warnings', role: 'group', 'aria-label': 'Warnings' },
    h('div', { class: 'line' }, h('button', { type: 'button', class: 'line grow opens', 'aria-expanded': String(open), onclick: () => { notices.isOpen = !open; draw(); } },
      icon('WARNING', 18, 'warn'), h('span', { class: 'medium' }, `${more.length + 1} warnings`), icon('CARET_RIGHT', 16, open ? 'plain down' : 'plain')), close),
    open && h('div', { class: 'rows' }, notices.warnings.map((one) => row({ key: one.key, height: null, leads: true, name: `${one.title}. Show the machine`, tip: 'Show the machine' }, () => showWarned(one),
      h('span', { class: 'lines grow' }, h('span', { class: 'medium' }, one.title), h('span', { class: 'small soft' }, withCode(sentence(one.fix))))))));
}
