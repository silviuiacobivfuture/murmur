// The list of keyboard shortcuts. Browsers keep some of the window's keys for
// themselves, so those are different here.

const SHORTCUTS = [
  ['On this page', [
    [`${COMMAND}+1 to ${COMMAND}+${TABS.length}`, 'Open a view'],
    ['Alt+Page Down', 'Next view, with Page Up the previous one'],
    [`${COMMAND}+K`, 'Go to a view, agent or team'],
    ['Alt+N', 'New message'],
    [`${COMMAND}+F`, 'Search in this view'],
    ['Tab, arrow keys', 'Move between controls'],
    ['Enter or Space', 'Use the marked control'],
    [`${COMMAND}+D`, 'Dismiss the shown problem'],
    [`${COMMAND}+R`, 'Reconnect now'],
    [`${COMMAND}+L`, 'Lock or unlock, if a PIN is set'],
    [`${COMMAND}+Plus, ${COMMAND}+Minus`, 'Larger or smaller'],
    ['F1 or ?', 'This list'],
    ['Escape', 'Close a dialog'],
  ]],
  ['Messages', [
    ['Alt+Up, Alt+Down', 'Previous or next conversation'],
    ['Enter', 'Send'],
    ['Shift+Enter', 'New line'],
    [`${COMMAND}+O`, 'Attach files'],
  ]],
  ['Clipboard', [
    ['Up, Down', 'Choose an item'],
    [`${COMMAND}+C`, 'Copy it'],
  ]],
  ['Home', [
    ['A', 'Allow the first message that waits'],
    ['D', 'Deny it'],
  ]],
];

function helpView() {
  const [general, ...others] = SHORTCUTS;
  return [
    overlayTitle('Keyboard shortcuts'),
    h('div', { class: 'scroll shortcuts', tabindex: 0 },
      h('div', null, shortcutList(general)),
      h('div', null, others.map(shortcutList))),
  ];
}

const shortcutList = ([title, keys]) => h('section', { key: title },
  h('h3', { class: 'heading' }, title),
  h('dl', null, keys.map(([key, what]) =>
    h('div', null, h('dt', null, h('kbd', null, key)), h('dd', null, what)))));
