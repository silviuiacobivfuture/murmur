// What a machine did by itself after an update, and what waits for the Human there.

// Null for a machine that was just installed and has nothing to say.
function movedOf({ facts }) {
  const moved = facts && facts.moved;
  return moved && ((moved.before && moved.steps.length) || openSteps(moved).length) ? moved : null;
}
const openSteps = ({ steps }) => steps.filter(({ state: how }) => ['waits', 'failed'].includes(how));

// One line beside the name of the machine, or null.
function movedInShort(machine) {
  const moved = movedOf(machine);
  const open = moved ? openSteps(moved) : [];
  return open.length > 1 ? `${open.length} things wait after the update` : open.length ? oneLine(open[0].said, 120) : null;
}

// As `UpdateStep::title`.
const MOVED_TITLES = {
  service: 'Start with the computer', desktop_part: 'Boxes and notifications', keys: 'Keys', press_keys: 'Keys of other programs',
  plugin: 'Claude Code plugin', claudes: 'Open Claudes', window: 'Window of murmur', lead: 'Lead of the room',
};
const MOVED_LOOKS = { done: ['CHECK_CIRCLE', 'good'], kept: ['CHECK_CIRCLE', 'plain'], login: ['WARNING', 'warn'], waits: ['WARNING', 'warn'], failed: ['WARNING_CIRCLE', 'bad'] };

function movedPart(machine) {
  const { version, before, steps } = movedOf(machine);
  const away = machine.online ? null : `${machine.name} is offline`;
  return [
    h('h3', { key: 'moved', class: 'medium' }, `Updated${before ? ` from ${oneLine(before, 40)}` : ''} to ${oneLine(version, 40)}`),
    steps.map(({ step, state: how, said, why, fix, agents = [] }) => {
      const title = MOVED_TITLES[step] || oneLine(step, 40);
      return h('div', { key: step, class: 'lines' }, badge(MOVED_LOOKS[how][0], title, MOVED_LOOKS[how][1]),
        note(clean([said, why, fix && `What to do: ${fix}`].filter(Boolean).join('. '))),
        how === 'failed' && line(button('Try again', () => setThere(machine, localAsk('repair'), 'Tried again'), { id: `moved-${step}`, name: `Try again: ${title}`, icon: 'ARROWS_CLOCKWISE', blocked: blocked() || away })),
        how === 'waits' && agents.length > 0 && note('Start them again:'),
        how === 'waits' && agents.length > 0 && h('div', { class: 'line wraps' }, agents.map((agent) => button(`Restart ${agent}`, () => openOverlay(restartAgent(machine, agent)), { id: `moved-${agent}`, icon: 'ARROWS_CLOCKWISE', blocked: blocked() || away }))));
    }),
  ];
}
