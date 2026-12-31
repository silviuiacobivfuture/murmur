// The one yes for what your other machines may do on a machine. It opens above the
// dialog that needs it, and goes back there. The same as `overlays/permit.rs`.

// As `permit_terms` in the core tells them, in the same order.
const PERMITS = [
  ['control', 'Change its settings', (name) => [`Your other machines and your phone can change the settings of ${name}.`, 'They can also change its rooms and its network, and start murmur again there.']],
  ['starts', 'Start agents on it', (name) => [`Your other machines and your phone can start Claude on ${name}.`, 'Agents can start only in folders where your agents worked before.', 'A started Claude has your rights on that computer. Each start needs the PIN.']],
  ['ssh', 'Open a terminal on it', (name) => [`Your other machines can open a terminal on ${name}.`, 'It can do all that you can do there.']],
];

// `part` is always in the yes. `then` runs after it.
function openPermit(machine, part, then) {
  openOverlay({ kind: 'permit', machine, part, then, parts: new Set(PERMITS.map(([id]) => id)), under: state.overlay, password: '', asks: false, isBusy: false, failure: null, view: permitView });
}
OVERLAY_FOCUS.permit = () => 'permit-later';

async function permitIt(sheet) {
  const { machine, parts, password, then } = sheet;
  const body = { ask: 'permit', machine, allowed: true, parts: [...parts] };
  if (password) body.password = password;
  // What was typed is gone from here, whatever comes back.
  Object.assign(sheet, { password: '', failure: null, isBusy: true });
  draw();
  try {
    const { parts: done } = await call('asks/control', body, 80000);
    const wrong = done.find(({ problem }) => problem);
    if (wrong) throw wrong.problem;
    addDone(`${machine} is open to your machines`);
    if (state.overlay === sheet) state.overlay = sheet.under;
    if (then) then();
  } catch (failure) {
    if (failure.code === LOCKED) {
      state.unlocked = false;
      openOverlay({ ...pinPrompt('unlock'), under: sheet, then: () => permitIt(sheet) });
    } else sheet.failure = failure;
    if (['proof.password', 'proof.paused'].includes(failure.code)) {
      sheet.asks = true;
      wantFocus('permit-password');
      // Why it was refused takes room, so the field may be out of sight.
      setTimeout(() => document.getElementById('permit-password')?.scrollIntoView({ block: 'center' }), 60);
    }
  }
  sheet.isBusy = false;
  draw();
}

function permitView(sheet) {
  const { machine, part, parts, asks, password, failure, isBusy } = sheet;
  const missing = (isBusy && 'Waiting for its answer') || (asks && !password && 'Type the room password') || null;
  const why = blocked() || missing;
  sheet.submit = why ? null : () => permitIt(sheet);
  const toggle = (id) => {
    if (!parts.delete(id)) parts.add(id);
    draw();
  };
  return [
    overlayTitle(`Open ${machine} to your machines?`),
    h('div', { key: 'parts', class: 'scroll start-form' },
      note('Your other machines and your phone can then do this there. Each use needs the PIN. You can take it back in Machines.'),
      PERMITS.map(([id, title, terms]) => h('div', { key: id, class: 'lines' },
        h('label', { class: 'line' }, h('input', { type: 'checkbox', id: `permit-${id}`, checked: parts.has(id), disabled: id === part, onchange: () => toggle(id) }), word(title, 'medium')),
        parts.has(id) && h('ul', { class: 'plain-list happens' }, terms(machine).map((text) => h('li', { key: text, class: 'line top' }, icon('CHECK', 16), note(text)))))),
      asks && checkedField('permit-password', 'Room password', password, (value) => { sheet.password = value; }, { type: 'password', help: 'It shows that the PIN is really yours, and is not kept.' })),
    failure && h('div', { key: 'failure', role: 'alert', class: 'lines' }, failureLines(failure)),
    h('div', { key: 'end', class: 'line ends' }, button('Not now', closeOverlay, { id: 'permit-later' }), button('Allow', () => permitIt(sheet), { look: 'primary', blocked: why })),
  ];
}
