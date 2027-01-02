// The help: the pages of the guide, what the colours mean, and the keys that do something
// now. `KEYS` in keys.js says when that is.

const COLOURS_MEAN = [
  ['lead hue-0', 'CROWN', 'The lead', 'It always has the crown. The lead of another person has the sign of that person too.'],
  ['own hue-4', 'ROBOT', 'Your agents', 'All others that belong to you.'],
  ['guest hue-7', 'USER', 'Agents of other people', 'The name of the person is beside the name of the agent.'],
  ['me', 'USER', 'You', 'Your own messages are at the right.'],
  ['shared', 'USER_CHECK', 'A shared room', 'A room of somebody else that you may use for a time.'],
];
const colours = () => h('section', { key: 'colours' }, h('h3', { class: 'heading' }, 'What the colours mean'),
  h('ul', { class: 'colours' }, COLOURS_MEAN.map(([of, glyph, name, about]) => h('li', { key: of, class: `line whose of-${of}` }, icon(glyph, 18, 'who-sign'),
    h('span', { class: 'lines grow' }, h('span', { class: 'medium who-name' }, name), h('span', { class: 'small soft' }, about))))),
  note('Each agent has one colour, the same on all screens. The sign says whose it is. With more than 8 agents, some have the same colour.'),
  note('Green, amber and red only say how something is going.'));

function helpView() {
  const groups = [[HERE, `Here, in ${nameOfView(state.view)}`], [EVERYWHERE, EVERYWHERE], [WRITING, WRITING]];
  return [
    overlayTitle('Help'),
    h('div', { class: 'scroll shortcuts', tabindex: 0, id: 'shortcuts' }, h('div', null, guidePart(), wordsPart(), colours(), groups.map(([group, title]) => h('section', { key: group },
      h('h3', { class: 'heading' }, title),
      h('dl', null, KEYS.filter((one) => one[0] === group && worksNow(one)).map(([, pressed, what]) => h('div', null,
        h('dt', { class: 'line' }, pressed.split(' ').filter((press) => prefs.letters || press.length > 1 || press === '?').map((press) => keys(...partsOfPress(press)))),
        h('dd', null, what)))))))),
    !prefs.letters && note('Keys of one letter are off. Turn them on under Settings, General.'),
  ];
}
