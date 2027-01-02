// What murmur checks in one project: a level, or each check on its own, and the command
// that has to end well. Less than before needs the PIN, and more does not.

CARD_TEXTS.level = [() => 'The checks are unchanged', ({ said }) => said];

const projectOf = (key) => roomNow().projects.find((project) => project.key === key);
const isBusyLevel = (key) => isPending((action) => action.kind === 'level' && action.key === key);

function setLevel(key, what, said) {
  act({ kind: 'level', key, said, path: 'asks/task', body: { ask: 'levels', project: key, ...what } });
}

// At once if it checks more. Else the Human sees what ends, and gives the PIN.
function chooseLevel(key, next) {
  const before = levelOf(projectOf(key));
  const said = `Checks of ${key}: ${levelWord(next)}`;
  if (!isLooser(next, before)) {
    setLevel(key, { set: next }, said);
    return;
  }
  const ends = checksOf(before).filter((check) => !checksOf(next).includes(check));
  const lines = ends.map((check) => CHECKS_SAID[check][2]);
  if (before.preset === 'strict' && next.preset !== 'strict') lines.unshift('Only risky tasks need your yes. The others begin without you.');
  const isOff = next.preset === 'off';
  askForPin(askChange({
    title: isOff ? `Let agents work free in ${key}?` : `Check less in ${key}?`,
    changes: [['Checks', levelWord(before), levelWord(next)]],
    effects: { title: 'What changes', lines },
    rest: isOff ? 'the tasks in Plane. You can turn the checks on again at any time.' : 'the tasks themselves, and all other checks.',
    yes: isOff ? 'Turn the checks off' : 'Check less', isDanger: true,
    run: () => setLevel(key, { set: next }, said),
  }));
}

// In a room without a PIN the daemon refuses this, and `act` then asks to set one.
function askForPin(sheet) {
  if (state.status.pin_set) openWithPin(sheet);
  else openOverlay(sheet);
}

function toggleCheck(key, check) {
  const before = levelOf(projectOf(key));
  const on = checksOf(before);
  chooseLevel(key, { preset: 'own', checks: ALL_CHECKS.filter((one) => (one === check ? !on.includes(one) : on.includes(one))) });
}

function saveProgram(key, text) {
  const before = projectOf(key).program || '';
  askForPin(askChange({
    title: text ? `Change the check command of ${key}?` : `Take the check command of ${key} away?`,
    changes: [['Check command', before || 'None', text || 'None']],
    effects: { title: 'What it means', lines: text ? ['Each worker runs this command on its own machine before it finishes a task.', 'It runs with the permissions of that agent.'] : ['No command has to end well any more.'] },
    yes: text ? 'Use this command' : 'Take it away', isDanger: !text,
    run: () => setLevel(key, { program: text }, text ? `New check command for ${key}` : `${key} has no check command now`),
  }));
}

function checksView(key) {
  const project = projectOf(key);
  if (!project) return empty('SHIELD_CHECK', 'This project is not in the room', 'Give an agent this project first.', button('Show the agents', () => openPart('agents'), { look: 'primary' }));
  const level = levelOf(project);
  const on = checksOf(level);
  const reason = blocked() || (guest() ? 'Only the owner of the room changes this' : null) || (isBusyLevel(key) ? 'The change is on its way' : null);
  const isForced = roomNow().finisher === 'human' && level.preset !== 'off';
  return column(`checks ${key}`, WIDEST,
    section('level', 'How much murmur checks', null,
      note('More checks find more mistakes, and take more time. This counts for all machines of the room.'),
      h('div', { class: 'levels', role: 'radiogroup', 'aria-label': `Checks of ${key}` }, Object.entries(PRESETS).map(([preset, [name, about]]) => {
        const isNow = level.preset === preset;
        return h('button', { key: preset, type: 'button', id: `level-${preset}`, class: `row bleed level ${isNow ? 'chosen' : ''}`, role: 'radio', 'aria-checked': String(isNow), 'aria-disabled': reason ? 'true' : null, 'data-tip': reason,
          onclick: reason || isNow ? null : () => chooseLevel(key, preset === 'own' ? { preset, checks: on } : { preset }) },
        icon(isNow ? 'CHECK_CIRCLE' : 'CIRCLE_DASHED', 20, isNow ? 'accent' : 'plain'), h('span', { class: 'lines grow' }, h('span', { class: 'medium' }, name), h('span', { class: 'small soft' }, preset === 'own' && !isNow ? 'Choose each check below.' : about)));
      })),
      note(wayWords((check) => on.includes(check) || (check === 'you_finish' && isForced), level.preset === 'off'))),
    section('checks', 'Each check', null, level.preset === 'off'
      ? note('All checks are off. Turn one on, and this becomes your own choice.')
      : note('Turn one on or off, and this becomes your own choice.'),
    h('div', { class: 'checks' }, ALL_CHECKS.map((check) => checkLine(key, check, on.includes(check), check === 'you_finish' && isForced, reason, project)))),
    section('program', 'Check command', null, note('One command that shows whether the project still works, such as its tests. It counts while “Program check” is on.'),
      h('div', { class: 'check-command' }, valueRow(`program-${key}`, 'Command', project.program || '', { save: (text) => saveProgram(key, text), none: 'None yet', hint: 'scripts/check.sh', help: 'Leave it empty to take it away. A change needs your PIN.', blocked: reason, check: (text) => (text.length > 400 ? { what: 'This is too long. Put it into a file, and write its name here.' } : null) }))),
    level.preset !== 'off' && pacePart(key, reason),
  );
}

function checkLine(key, check, isSet, isForced, reason, project) {
  const [name, does, without, cost] = CHECKS_SAID[check];
  const isOn = isSet || isForced;
  const lacks = check === 'program' && isOn && !project.program;
  const why = isForced ? 'It is set for the whole room' : reason;
  return h('div', { key: check, class: 'check-line' },
    h('div', { class: 'lines grow' }, h('span', { id: `check-${check}`, class: 'medium' }, name), h('span', { class: 'small' }, isOn ? does : without),
      isOn && !isForced && h('span', { class: 'small soft' }, `Costs: ${cost.charAt(0).toLowerCase()}${cost.slice(1)}`),
      lacks && badge('WARNING', 'There is no command yet, so nothing is checked', 'warn'),
      isSet && !why && line(button('Pass once', () => passOnce(key, check), { small: true, tip: 'The tasks that are open now do not need it', 'aria-label': `Pass once: ${name}` })),
      isForced && h('span', { class: 'line wraps small soft' }, 'The room says so for all projects.', button('Open the room', () => openPart('tasks'), { small: true }))),
    h('button', { type: 'button', class: `switch ${isOn ? 'on' : ''}`, role: 'switch', 'aria-checked': String(isOn), 'aria-labelledby': `check-${check}`, 'aria-disabled': why ? 'true' : null, 'data-tip': why, onclick: why ? null : () => toggleCheck(key, check) },
      h('span', { class: 'track-of' }, h('span', { class: 'knob' })), h('span', { class: 'small medium' }, isOn ? 'On' : 'Off')));
}
