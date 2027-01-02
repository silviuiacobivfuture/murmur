// Removes an agent from the room. For the lead, the Human says in the same step who leads
// next, so the room is not without one by accident.

function leaves(who, next) {
  const agent = address(who);
  const machine = machines().find(({ name }) => name === agent.machine);
  return {
    kind: 'dismiss', path: 'dismiss', body: { agent, next },
    change: { change: 'dismiss', machine: machine ? hex(machine.id) : '', agent: agent.agent },
  };
}

const dismissAgent = (machine, agent) => {
  const who = `${agent}@${machine.name}`;
  if (isLead(who)) return { kind: 'dismiss-lead', agent: who, next: null, view: dismissLeadView };
  return askFirst(`Remove ${who} from the room?`,
    'It stops receiving messages and has no role or project here any more. The Claude session keeps running and can join again. Its messages stay in the history.',
    'Remove agent', leaves(who));
};
OVERLAY_FOCUS['dismiss-lead'] = () => 'confirm-cancel';

function dismissLeadView(sheet) {
  const { agent, next } = sheet;
  const ways = [
    ...otherLeads(agent).map(([who, title]) => [who, 'ROBOT', title, `${who}. It leads from now on.`]),
    ['new', 'PLUS', 'Start a new lead', 'You choose where. It gets a summary of what was going on.'],
    ['nobody', 'PROHIBIT', 'Nobody for now', 'Nobody gives out work here, and murmur asks no more.'],
  ];
  const go = () => {
    if (next === 'new') return startLead({ removes: agent });
    state.overlay = null;
    return act(leaves(agent, next === 'nobody' ? next : { agent: address(next) }));
  };
  return [
    overlayTitle(`Remove ${agent} from the room?`),
    note('It is the lead. It gets no more messages, and has no role or project here any more. Its Claude session keeps running and can join again.'),
    h('div', { key: 'next', class: 'scroll start-form', role: 'radiogroup', 'aria-label': 'Who leads next?' }, word('Who leads next?', 'medium'),
      ways.map(([id, glyph, title, about]) => choiceRow({ key: id, isOn: next === id, glyph, title, about }, () => {
        sheet.next = id;
        draw();
      }))),
    overlayButtons(button(next === 'new' ? 'Go on' : 'Remove agent', go, { look: next === 'new' ? 'primary' : 'danger', blocked: blocked() || (next ? null : 'Choose who leads next') })),
  ];
}
