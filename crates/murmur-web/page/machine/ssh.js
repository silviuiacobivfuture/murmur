// Terminals of a machine: inside this page, as a window on a machine of the Human, and
// what has to be allowed for them.

const askSsh = (id, ask, more = {}) => call('asks/ssh', { ask, machine: machineById(id).name, ...more }, 45000);

async function lookSsh(id) {
  const known = gaugesOf(id);
  if (known.sshBusy) return;
  known.sshBusy = true;
  try {
    known.ssh = await askSsh(id, 'look');
    known.sshFailure = null;
  } catch (failure) {
    if (failure.code === LOCKED) state.unlocked = false;
    known.sshFailure = failure;
  }
  known.sshBusy = false;
  draw();
}

// What the Human does where the server is missing. murmur never turns one on.
const SERVER_STEPS = {
  macos: ['On that Mac, open System Settings, General, Sharing.', 'Turn on Remote Login.'],
  windows: ['On that machine, open PowerShell as administrator.', ['Install the server:', 'Add-WindowsCapability -Online -Name OpenSSH.Server~~~~0.0.1.0'], ['Start it:', 'Start-Service sshd'], ['Start it with the machine:', 'Set-Service sshd -StartupType Automatic']],
  linux: ['On that machine, install the package openssh-server. Arch calls it openssh.', ['Turn it on:', 'sudo systemctl enable --now sshd'], ['On Debian and Ubuntu:', 'sudo systemctl enable --now ssh']],
};

const copyCommand = async (text) => {
  try {
    await navigator.clipboard.writeText(text);
    addDone('Copied');
  } catch {
    addProblem('Nothing was copied', { message: 'the browser did not allow it', why: 'it needs a secure connection', fix: 'select the text and copy it yourself' });
  }
  draw();
};

const commandLine = (text) => h('div', { class: 'line command-line' }, h('pre', { class: 'grow' }, text), iconButton('COPY', `Copy ${text}`, () => copyCommand(text)));

function allowSsh(machine) {
  const { ssh } = gaugesOf(hex(machine.id));
  return { kind: 'allow-ssh', view: allowView, machine: hex(machine.id), isPaused: Boolean(ssh && ssh.is_paused), password: '', needsPassword: false, failure: null, waiting: false };
}

function allowView(overlay) {
  const machine = machineById(overlay.machine);
  if (!machine) return null;
  const { needsPassword, failure } = overlay;
  const { ssh } = gaugesOf(overlay.machine);
  const reason = blocked() || (overlay.waiting ? 'Wait a moment' : needsPassword && !overlay.password ? 'Enter the room password first' : null);
  overlay.submit = async () => {
    if (reason) return;
    const password = overlay.password || null;
    const action = {
      kind: 'ssh', allowed: true, machine: machine.name, path: 'asks/ssh', body: { ask: 'allow', machine: machine.name, allowed: true, password }, patience: 45000,
      after: () => lookSsh(overlay.machine),
    };
    Object.assign(overlay, { sent: action, waiting: true, password: '', failure: null });
    draw();
    await act(action);
    const wants = overlay.failure && ['proof.password', 'proof.paused', 'proof.wrong_password'].includes(overlay.failure.code);
    if (wants && !overlay.needsPassword) Object.assign(overlay, { needsPassword: true, failure: null });
    if (state.overlay === overlay) wantFocus(wants ? 'allow-password' : 'overlay-cancel');
  };
  return [
    overlayTitle(`Allow terminals on ${machine.name}?`),
    h('ul', { class: 'effects' }, [
      `You can open a terminal there, as ${ssh ? oneLine(ssh.user, 60) : 'the user that runs murmur'}. Each one needs your PIN.`,
      'Your agents may ask to run one command there. You see each command first.',
      'You can take this back at any time.',
    ].map((text) => h('li', null, text))),
    overlay.isPaused && note('The PIN of the room changed since your last yes. So that yes does not count now.'),
    needsPassword && [note(`${machine.name} wants the password of the room, because only you know it.`),
      checkedField('allow-password', 'Room password', overlay.password, (value) => { overlay.password = value; }, { type: 'password', autocomplete: 'off' })],
    failure && h('div', { key: 'failure', role: 'alert' }, failureLines(failure)),
    overlayButtons(button('Allow', overlay.submit, { id: 'ssh-yes', look: 'primary', blocked: reason })),
  ];
}

const forbidSsh = (machine) => askFirst(`Forbid terminals on ${machine.name}?`, 'Terminals in this page end at once. SSH connections that are open now go on until you close them.', 'Forbid', {
  kind: 'ssh', allowed: false, machine: machine.name, path: 'asks/ssh', body: { ask: 'allow', machine: machine.name, allowed: false }, after: () => lookSsh(hex(machine.id)),
});

Object.assign(CARD_TEXTS, {
  ssh: [({ machine }) => `Terminals on ${machine} are unchanged`, ({ machine, allowed }) => `Terminals on ${machine} are ${allowed ? 'allowed' : 'forbidden'}`],
  'ssh-window': [({ on }) => `No terminal opened on ${on}`, ({ on }) => `The terminal opens on ${on}`],
});

// Does it at once, or after the PIN.
const afterPin = (run) => (isLocked() ? openOverlay({ ...pinPrompt('unlock'), then: run }) : run());

const toTerminal = (machine) => afterPin(() => withScript(terminalScript, (made) => made.openTerminal(machine)));

// Where the Human sits: a phone has no window, so they choose a machine.
function windowButton(machine) {
  const open = (on) => act({ kind: 'ssh-window', on, path: 'asks/ssh', body: { ask: 'window', machine: machine.name, on }, patience: 45000 });
  const places = machines().filter((other) => other !== machine && isMine(other) && other.online);
  if (!places.length) return null;
  return menuButton('ssh-window', 'Open a terminal window on', 'Open a window on', places.map(({ name, is_this: isThis }) => [name, name, isThis ? 'This machine serves the page' : '', 'DESKTOP']), null, open, blocked());
}

function serverLines(machine, ssh) {
  if (ssh.server && !ssh.problem) return [stateLineOf('SSH server', badge('CHECK_CIRCLE', 'Ready', 'good'), `Port ${ssh.port}. It is for windows, and the command murmur ssh ${machine.name}.`)];
  const steps = SERVER_STEPS[ssh.system] || SERVER_STEPS.linux;
  return [
    stateLineOf('SSH server', badge('WARNING', ssh.server ? 'Not ready' : 'No SSH server', 'warn'), 'Only a terminal window needs it. A terminal in this page works without.'),
    ssh.server ? failureLines(ssh.problem) : h('ol', { class: 'lines server-steps' }, steps.map((step) => h('li', null, Array.isArray(step) ? [step[0], commandLine(step[1])] : step))),
    line(button('Check again', () => lookSsh(hex(machine.id)), { id: 'ssh-check', icon: 'ARROWS_CLOCKWISE', blocked: blocked() || (gaugesOf(hex(machine.id)).sshBusy ? 'It is being checked' : null) })),
  ];
}

const stateLineOf = (name, mark, about) => h('div', { key: name, class: 'lines' }, h('div', { class: 'line' }, h('span', { class: 'medium grow' }, name), mark), about && h('p', { class: 'small soft' }, about));

function terminalPart(machine) {
  const id = hex(machine.id);
  const { ssh, sshFailure } = gaugesOf(id);
  if (sshFailure) {
    return h('div', { key: 'failed', class: 'lines', role: 'alert' }, failureLines(sshFailure), line(button('Try again', () => {
      gaugesOf(id).sshFailure = null;
      draw();
    }, { id: 'ssh-again' })));
  }
  if (!ssh) return note('Asking the machine');
  const isOpen = terminalScript.made && terminalScript.made.hasTerminal(id);
  const isWindows = ssh.system === 'windows';
  if (!ssh.allowed || ssh.is_paused) {
    return [
      stateLineOf('Terminals', badge('LOCK', ssh.is_paused ? 'Paused' : 'Not allowed yet', 'warn'), ssh.is_paused
        ? 'The PIN of the room changed. Allow it again to go on.' : `Nobody can open a terminal on ${machine.name} through murmur. You allow it once.`),
      line(button(ssh.is_paused ? 'Allow again' : 'Allow', () => openWithPin(allowSsh(machine)), { id: 'ssh-allow', look: 'primary', blocked: blocked() || (guest() && 'Only possible in a room of yours') })),
    ];
  }
  return [
    stateLineOf('Terminals', badge('CHECK_CIRCLE', isOpen ? 'Connected' : 'Allowed', 'good'), `As ${oneLine(ssh.user, 60)}. Each new terminal needs your PIN.`),
    isWindows && note('Windows cannot show a terminal in this page. Open a window instead.'),
    h('div', { key: 'open', class: 'line wraps' }, !isWindows && button(isOpen ? 'Back to the terminal' : 'Open a terminal', () => toTerminal(machine), { id: 'terminal-open', icon: 'KEYBOARD', look: 'primary', blocked: blocked() }), windowButton(machine)),
    serverLines(machine, ssh),
    line(button('Forbid terminals', () => openOverlay(forbidSsh(machine)), { id: 'ssh-forbid', look: 'danger', blocked: blocked() })),
  ];
}
