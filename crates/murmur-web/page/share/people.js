// Everybody in the room, on the page of a room: what each may do here, and until when.

const openGive = (name = null) => openOverlay(giving(name));

function peoplePart() {
  const { humans, invitations, pin_set: pinSet } = state.status;
  const own = humans.find((human) => human.is_you);
  const isOwner = !own || own.is_owner;
  // Otherwise an agent that runs commands could invite a machine as the Human.
  const noPin = pinSet ? null : `Only on ${thisMachine()}: run \`murmur pin set\` there first`;
  const borrowedHere = borrowed().filter(({ room }) => room === (here.id || ''));
  return [
    line(button('Share this room', () => openGive(), { icon: SIGN, look: 'primary', blocked: blocked() })),
    note('Somebody else can then see your agents here, or use them, for a time that you choose.'),
    block({ key: 'humans' }, humans.map((human, index) => humanLine(human, isOwner, index)),
      invitations.map((invitation, index) => invitationLine(invitation, index))),
    borrowedHere.length > 0 && h('div', { key: 'got', class: 'block rows' }, borrowedHere.map((one) => row({ key: one.key, height: null, bleed: true, leads: true, 'data-item': '' }, () => openShared(one.key),
      sign(18), h('span', { class: 'lines grow' }, word(`${personOf(one.human)} gave you access`, 'medium shared'), h('span', { class: 'small soft' }, stateOfShare(one)))))),
    wishesPart(),
    didPart(),
    isOwner
      ? [line(button('Invite somebody', () => withScript(sheets, ({ inviteHuman }) => openWithPin(inviteHuman(own && own.name))), { icon: 'USER_PLUS', blocked: blocked() })),
        note('They take part with their own machines and agents and decide about those themselves. To add a machine of your own, run `murmur setup` on it.')]
      : [line(button('Invite another machine of yours', () => withScript(sheets, ({ inviteMachine }) => openWithPin(inviteMachine())), { icon: 'USER_PLUS', blocked: blocked() || noPin })),
        note('Your machines in this room follow you alone. Inviting one needs your PIN, so that no agent can do it in your name.')],
  ];
}

// Away if none of their machines is there.
const isThere = ({ machines: names_ }) => machines().some(({ name, online }) => online && names_.includes(name));

function humanLine(human, isOwner, index) {
  const share = human.name && !human.is_you && givenTo(human.name);
  const about = human.is_you ? (human.is_owner ? 'Owner' : 'Invited')
    : `${isThere(human) ? 'Online' : 'Offline'}. ${share ? `${LEVEL_NAMES[share.level]}, ${share.until ? `until ${endOfAccess(share.until)}, ${timeOf(share)}` : timeOf(share)}. On ${share.machines.join(', ')}` : 'Own agents only'}`;
  return h('div', { key: `human ${index}`, class: 'line top wraps person' }, share ? sign(20) : icon('USER', 20),
    h('div', { class: 'lines grow' }, h('p', { class: 'line wraps' }, h('span', { class: 'medium wrapped' }, called(human)), human.is_owner && !human.is_you && faint('owner'), faint(oneLine(human.machines.join(', '), 200))),
      h('p', { class: `small wrapped ${share ? 'shared' : 'soft'}` }, about)),
    h('div', { class: 'line wraps person-acts' },
      human.is_you && button(human.name ? 'Change your name' : 'Choose your name', () => openOverlay({ kind: 'name', view: nameView, name: human.name || '' }), { icon: 'PENCIL_SIMPLE', blocked: blocked() }),
      !human.is_you && human.name && button('Write', () => withScript(personScript, ({ openPerson }) => openPerson(human.name)), { icon: 'CHAT_TEXT', 'aria-label': `Write to ${human.name}` }),
      !human.is_you && human.name && button('Ask for an agent', () => askForAgent(human.name), { icon: 'ROBOT', blocked: blocked(), 'aria-label': `Ask ${human.name} for an agent` }),
      !human.is_you && human.name && button(share ? 'Change' : 'Give access', () => openGive(human.name), { 'aria-label': share ? `Change the access of ${human.name}` : `Give ${human.name} access`, blocked: blocked() }),
      share && endButton(share, here.id || '', 'End access'),
      !human.is_you && human.name && isOwner && button('Remove', () => openOverlay(removeHuman(human.name)), {
        icon: 'TRASH', look: 'bare', bareIcon: true, blocked: blocked(), 'aria-label': `Remove ${human.name} from the room`, tip: 'Remove from the room',
      })));
}

// What each guest had done here, as the computer knows it, also after the end of their
// access. It is asked for while this is looked at, and not more often than this.
const DONE_REST = 5000;
const FIRST_DONE = 5;
const doneKey = (name) => `${here.id || ''} ${name}`;

async function loadDone(name) {
  const key = doneKey(name);
  const known = shares.done.get(key) || { list: [], at: 0, count: FIRST_DONE, failure: null };
  if (Date.now() - known.at < DONE_REST) return;
  shares.done.set(key, Object.assign(known, { at: Date.now() }));
  const before = JSON.stringify([known.list, known.failure]);
  try {
    const { done } = await call('asks/share', { ask: 'done', by: name }, 25000, here.id || '');
    Object.assign(known, { list: done || [], failure: null });
  } catch (failure) {
    // What was known stays.
    known.failure = failure;
  }
  if (JSON.stringify([known.list, known.failure]) !== before) draw();
}

function didPart() {
  return others().map(({ name }) => {
    loadDone(name);
    const known = shares.done.get(doneKey(name));
    const { list, count } = known;
    // Somebody who never had access has no list, so that is no news.
    const failure = (list.length || givenTo(name)) && known.failure;
    if (!list.length && !failure) return null;
    return section(`did ${name}`, `What ${name} did`, null,
      failure && h('p', { class: 'small bad wrapped', role: 'alert' }, `The newest may be missing: ${clean(failure.message)}`),
      h('div', { class: 'block rows' }, list.slice(0, count).map((one) => doneRow(name, one))),
      list.length > count && line(button(`Show ${Math.min(list.length - count, 20)} more`, () => {
        known.count += 20;
        draw();
      }, { 'aria-label': `Show more of what ${name} did` })));
  });
}

// An agent that is still there can be opened.
function doneRow(name, { at: { millis, counter }, machine, act }) {
  const [glyph, text, agent] = doneWords(act);
  const who = agent && `${agent}@${machine}`;
  const key = `${millis} ${counter} ${machine}`;
  const kids = [icon(glyph, 18, 'shared'), h('span', { class: 'lines grow' }, h('span', { class: 'medium two-lines' }, text),
    h('span', { class: 'small soft', 'data-tip': exact(millis) }, `${when(millis)} · ${machine}`))];
  return recipients().includes(who)
    ? row({ key, height: null, bleed: true, leads: true, name: `${text}, ${when(millis)}. Open ${who}` }, () => openConversation(who), ...kids)
    : h('div', { key, class: 'line done-line' }, kids);
}

function invitationLine({ human, expires }, index) {
  const whom = invited(human);
  const cancel = () => act({ kind: 'uninvite', human, path: 'uninvite', body: { human } });
  return h('div', { key: `invitation ${index}`, class: 'line wraps' }, icon('CLOCK', 18),
    grow(word(`Invitation for ${whom}`, 'medium'), faint(`not used yet, works until ${exact(expires)}`)),
    button('Cancel', cancel, { blocked: blocked(), 'aria-label': `Cancel the invitation for ${whom}` }));
}

const removeHuman = (human) => askWithPassword(`Remove ${human} from the room?`,
  `All machines of ${human} leave the room. They keep what they already received, and need a new invitation to come back.`,
  'Remove from room', { kind: 'exclude', human, path: 'exclude', body: { human } });
