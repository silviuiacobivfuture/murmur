// Which machine is the main one, and where new leads start, on the page of a room.

const askRole = (role, to) => act({ kind: 'role', path: 'role', role, to, body: { role, to } });

// Why a machine cannot have a role now, or null.
function cannotTake(machine, role) {
  if (!machine.online) return `${machine.name} is offline`;
  const facts = roleFacts(machine);
  if (!facts) return `${machine.name} needs a newer murmur`;
  return role === 'main' && !facts.able ? `${machine.name} cannot serve the page` : null;
}

function roleSettings(role, name, about) {
  const holder = rolesNow()[role];
  const request = requestFor(role);
  const others = ownMachines().filter((machine) => !holder || machine.name !== holder.machine);
  const fit = others.filter((machine) => !cannotTake(machine, role));
  const whyNot = others.map((machine) => cannotTake(machine, role)).filter(Boolean);
  const how = holder && holderStates(holder);
  const closed = role === 'home' && guest();
  let change = null;
  if (request) change = button('Answer the request', () => openOverlay({ kind: 'takeover', key: idOf(request.id) }), { icon: 'ARROWS_LEFT_RIGHT', look: 'primary' });
  else if (fit.length && !closed) {
    change = menuButton(`role-${role}`, role === 'main' ? 'Move the main machine to another one' : 'Start new leads on another machine', 'Move to', fit.map((machine) =>
      [machine.name, machine.name, 'Asks you to accept it first. Nothing moves before that.']), null, (to) => askRole(role, to));
  }
  return [
    h('div', { key: role, class: 'line wraps machine-line' }, grow(word(name, 'medium'), holder ? word(holder.machine, 'strong') : faint('Not known yet'),
      how ? badge('DESKTOP', how[0], how[1]) : holder && !holder.is_chosen && faint('chosen by murmur')), change),
    note([about, how && how[2], closed && `${closed}.`, !closed && !fit.length && (whyNot.length
      ? `It cannot move now: ${whyNot.join(', ')}.` : 'You have no other machine in this room.')].filter(Boolean).join(' ')),
  ];
}

function orderSettings() {
  const { main, order } = rolesNow();
  const names = order.filter((name) => !main || name !== main.machine);
  if (!names.length) return null;
  const busy = isPending((action) => action.kind === 'order') ? 'Already changing' : null;
  const move = (index, by) => () => {
    const next = [...names];
    [next[index], next[index + by]] = [next[index + by], next[index]];
    act({ kind: 'order', path: 'order', body: { order: next } });
  };
  return [
    word(`If ${main ? main.machine : 'it'} is away`, 'medium'),
    note('After 2 minutes, the first of these that is on takes over by itself, and murmur tells you.'),
    names.map((name, index) => h('div', { key: `order ${name}`, class: 'line' }, faint(`${index + 1}.`), grow(word(name)),
      iconButton('ARROW_UP', `Move ${name} up`, move(index, -1), { blocked: blocked() || busy || (index ? null : 'It is the first already') }),
      iconButton('ARROW_DOWN', `Move ${name} down`, move(index, 1), { blocked: blocked() || busy || (index < names.length - 1 ? null : 'It is the last already') }))),
  ];
}

const mainSettings = () => block({ key: 'main machine' },
  roleSettings('main', 'Main machine', 'It serves this page for all of your rooms, to phones and browsers. Best is the one that is on the most.'),
  orderSettings());
const leadSettings = () => [
  block({ key: 'home machine' },
    roleSettings('home', 'New leads start on', 'Unless you choose another machine when you start one. It need not be the main machine.')),
  startSettings(),
];
