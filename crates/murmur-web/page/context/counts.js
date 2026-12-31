// What one agent really gets: all texts in the order in which they count, how long
// they are together, and who wrote each.

const LAYERS = { global: 'For all agents', room: 'For this room', agent: 'For this agent' };
const placeOfLayer = (key, who) => (key === 'agent' ? { agent: address(who) } : key);

function countsPart(doc) {
  const { of, read, info } = doc;
  const who = readerOf(doc);
  const all = ownAgents();
  const isKnown = read && read.who === who;
  return h('div', { key: 'part', id: 'scroll-text', class: 'scroll text-part' },
    !who ? note('You have no agent in this room yet. Each new one gets the texts at its start.') : [
      h('div', { key: 'whose', class: 'line wraps' }, h('span', { class: 'medium' }, 'What this agent gets'), isOfAgent(of) ? agentName(who)
        : menuButton('text-reader', `Agent: ${who}`, titleOf(who), all.map(({ who: one }) => [one, titleOf(one), one]), who, (one) => {
          doc.reader = one;
          readWhole(doc);
        })),
      !isKnown ? h('p', { key: 'wait', class: 'faint awaited' }, 'Reading') : read.failure ? h('div', { key: 'failure', class: 'lines' }, failureLines(read.failure)) : layersOf(doc, who, read)],
    layerOf(of) === 'global' && setting('Subagents', info.subagents ? 'They get the texts too. Each one costs the tokens again.' : 'They do not get the texts. Their agent tells them what they need.',
      button(info.subagents ? 'Turn off' : 'Turn on', () => changeText(doc, { ask: 'subagents', on: !info.subagents }, { kind: 'context-subagents', on: !info.subagents }), { blocked: blocked(), 'aria-label': `Texts for subagents: turn ${info.subagents ? 'off' : 'on'}` })));
}

function layersOf(doc, who, read) {
  const parts = new Map(read.parts.map((part) => [part.key, part]));
  // In the room of somebody else, the texts of one's own Human come later.
  const order = guest() ? ['room', 'global', 'agent'] : ['global', 'room', 'agent'];
  const total = read.parts.reduce((sum, { text }) => sum + lettersOf(text), 0);
  const isCut = read.parts.some(({ cut }) => cut);
  return [
    h('ol', { key: 'layers', class: 'layers', 'aria-label': 'The texts in their order' }, order.map((key, index) => layerRow(doc, who, key, parts.get(key), index === order.length - 1))),
    h('div', { key: 'size', class: 'lines' }, progress(total / MOST_TOGETHER, `${total} of ${MOST_TOGETHER} characters`),
      h('p', { class: `small ${isCut ? 'warn' : 'soft'}` }, isCut ? 'Together they are too long. murmur cuts the longest ones, and the agent can read them whole when it wants.' : `Together ${total} characters. About ${MOST_TOGETHER} fit into one start.`)),
    read.notes.map((one) => h('p', { key: one, class: 'line small warn' }, icon('WARNING', 16, 'own'), h('span', null, clean(one)))),
    note('If two texts disagree, the lower one counts. What you tell the agent yourself comes before all of them. No text gives it a right.')];
}

function layerRow(doc, who, key, part, isLast) {
  const place = placeOfLayer(key, who);
  const isHere = keyOfText(place) === keyOfText(doc.of);
  const isOpen = doc.open === key;
  const about = !part ? 'Nothing written' : `${lettersOf(part.text)} characters${part.cut ? ', cut' : ''}`;
  const turn = () => {
    doc.open = isOpen ? null : key;
    draw();
  };
  return h('li', { key, class: `layer ${part ? '' : 'none'} ${isHere ? 'here' : ''}` },
    h('div', { class: 'line' }, h('div', { class: 'lines grow' }, h('span', { class: 'medium' }, LAYERS[key]), h('span', { class: 'small soft' }, [about, isHere && 'open in the editor', isLast && 'counts most'].filter(Boolean).join(' · '))),
      part && button(isOpen ? 'Hide' : 'Read', turn, { 'aria-expanded': String(isOpen), 'aria-label': `${isOpen ? 'Hide' : 'Read'} the text ${LAYERS[key].toLowerCase()}` }),
      !isHere && button('Open', () => openContext(place, 'text'), { 'aria-label': `Open the text ${LAYERS[key].toLowerCase()}` })),
    isOpen && part && h('pre', { class: 'layer-text' }, clean(part.text)));
}
