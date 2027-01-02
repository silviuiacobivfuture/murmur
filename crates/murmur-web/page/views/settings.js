// How this page, this computer and new rooms work, in tabs, see `settings/tabs.js`. What
// belongs to one room is on its page, see `room/room.js`, and what belongs to a machine
// in `machines.js`.

function settingsView() {
  // Its parts come from some files. It is shown once all are there, so that no part moves.
  const late = [settingsScript, lazy, ownScript, backupScript, soundScript, sheets];
  for (const script of late) if (!script.made && !script.loading && !script.failure) loadScript(script);
  if (late.some((script) => script.loading && !script.made)) return [header('Settings', ''), waitFor('Opening')];
  return settingsScript.made ? settingsScript.made.view() : [header('Settings', ''), lateView(settingsScript, 'view')];
}

// Opens the settings at one of their parts, whichever tab it is in.
function openSettings(part) {
  openView('Settings');
  jumpLater('settings', part);
}

const thisMachine = () => (machines().find((machine) => machine.is_this) || { name: 'the computer' }).name;

// The first choice returns to what is inherited.
const inherited = (agent) => (agent
  ? ['Inherit', 'Uses the policy of its machine.']
  : ['Default', 'Uses Ask, the built-in policy.']);

function policyWaiting(machine, agent) {
  const waiting = waitingPolicy(hex(machine.id), agent);
  if (!waiting) return null;
  const name = waiting.policy ? look('policy', waiting.policy).word : inherited(agent)[0];
  return badge('CLOCK', `${name} waiting`, 'warn', `It takes effect when ${machine.name} is reachable again`);
}

function policyButton(machine, agent, current, label) {
  const whose = agent ? `${agent}@${machine.name}` : machine.name;
  const options = [[null, ...inherited(agent)],
    ...['ask', 'auto', 'inbox', 'block'].map((policy) => {
      const { word: name, about } = look('policy', policy);
      return [policy, name, about];
    })];
  const choose = (policy) => {
    if (policy === current) return;
    act({
      kind: 'policy', path: 'policy',
      body: { scope: agent ? { agent: { agent, machine: machine.name } } : { machine: machine.name }, policy },
      change: { change: 'policy', machine: hex(machine.id), agent, policy, whose },
    });
  };
  return menuButton(`policy-${hex(machine.id)}-${agent || ''}`, `Receive policy for ${whose}: ${label}`, label, options, current, choose);
}

function pageSettings() {
  const options = [['dark', 'MOON', 'Dark'], ['light', 'SUN', 'Light'], ['system', 'CIRCLE_HALF', 'System']];
  return block({ key: 'page' },
    h('div', { class: 'line wraps' }, word('Theme', 'medium'), segmented('Theme', options, prefs.theme, (theme) => {
      prefs.theme = theme;
      savePrefs();
      applyTheme();
      draw();
    })),
    layoutChoice(),
    h('div', { class: 'line tall-line' }, word('Save files to', 'medium'), word("Your browser's download folder", 'soft')));
}
