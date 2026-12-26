// Everybody in the session, as part of the settings.

function humanSettings({ humans, invitations, pin_set: pinSet }) {
  const own = humans.find((human) => human.is_you);
  const isOwner = !own || own.is_owner;
  const divided = (key, content) => [content, h('div', { key: `line ${key}`, class: 'divider' })];
  // Otherwise an agent that runs commands could invite a machine as the Human.
  const noPin = pinSet ? null : 'Run `murmur pin set` on the computer first';
  return card({ key: 'humans' },
    humans.map((human, index) => divided(`human ${index}`, humanLine(human, isOwner, index))),
    invitations.map((invitation, index) => divided(`invitation ${index}`, invitationLine(invitation, index))),
    isOwner
      ? [line(button('Invite somebody', () => openWithPin(inviteHuman(own && own.name)), { icon: 'USER_PLUS', blocked: blocked() })),
        note('They take part with their own machines and agents and decide about those themselves. To add a machine of your own, run `murmur setup` on it.')]
      : [line(button('Invite another machine of yours', () => openWithPin(inviteMachine()), { icon: 'USER_PLUS', blocked: blocked() || noPin })),
        note('Your machines in this session follow you alone. Inviting one needs your PIN, so that no agent can do it in your name.')]);
}

function humanLine(human, isOwner, index) {
  let change = null;
  if (human.is_you) {
    change = button(human.name ? 'Change your name' : 'Choose your name', () => openOverlay({ kind: 'name', name: human.name || '' }), {
      icon: 'PENCIL_SIMPLE', small: true, blocked: blocked(),
    });
  } else if (human.name && isOwner) {
    change = button('Remove', () => openOverlay(removeHuman(human.name)), {
      icon: 'TRASH', small: true, blocked: blocked(), 'aria-label': `Remove ${human.name} from the session`,
    });
  }
  return h('div', { key: `human ${index}`, class: 'line wraps' }, icon('USER', 18),
    grow(word(called(human), 'medium'), faint(human.is_owner ? 'owner' : 'invited'), faint(oneLine(human.machines.join(', '), 200))),
    change);
}

function invitationLine({ human, expires }, index) {
  const whom = invited(human);
  const cancel = () => act({ kind: 'uninvite', human, path: 'uninvite', body: { human } });
  return h('div', { key: `invitation ${index}`, class: 'line wraps' }, icon('CLOCK', 18),
    grow(word(`Invitation for ${whom}`, 'medium'), faint(`not used yet, works until ${exact(expires)}`)),
    button('Cancel', cancel, { small: true, blocked: blocked(), 'aria-label': `Cancel the invitation for ${whom}` }));
}

const removeHuman = (human) => askFirst(`Remove ${human} from the session?`,
  `All machines of ${human} leave the session. They keep what they already received, and need a new invitation to come back.`,
  'Remove from session', { kind: 'exclude', human, path: 'exclude', body: { human } });
