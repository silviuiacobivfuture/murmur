// Whose something is: of the lead, of an agent of this Human, of an agent of another
// person, or of the Human. Only this file decides it, and only `style/whose.css` paints it.

const WHOSE = { lead: 'CROWN', own: 'ROBOT', guest: 'USER', me: 'USER', group: 'USERS_THREE', gone: 'ROBOT', shared: 'USER_CHECK' };

// `who` is an address, a group, or null for the Human. `person` is the name of the other
// Human, where a message tells it. It stays beside the crown of a lead of somebody else.
function lookOf(who, person = null) {
  const made = (of, human = null) => ({ of, paint: `whose of-${of}`, icon: WHOSE[of], person: human });
  if (!who) return person ? made('guest', person) : made('me');
  if (isGroup(who)) return made('group');
  const found = agentAt(who);
  const human = (found && otherOf(found.machine)) || person;
  const look = isLead(who) ? made('lead', human) : human ? made('guest', human) : made(found ? 'own' : 'gone');
  // The sign says what it is, and the colour which one it is. An older murmur gives none.
  if (found && Number.isInteger(found.agent.hue)) look.paint += ` hue-${found.agent.hue % 8}`;
  return look;
}

// Of a message: what a guest wrote in the name of the Human has the look of a shared room.
const lookOfItem = (item, author) => item.by_guest && !author ? { of: 'shared', paint: 'whose of-shared', icon: WHOSE.shared, person: null } : lookOf(author, otherAuthor(item));

const whoIcon = (look, pixels = 16) => icon(look.icon, pixels, 'who-sign');
// The person that an agent belongs to, with the sign of a person.
const ownerMark = ({ person }) => person && h('span', { class: 'at whose of-guest owner', 'data-tip': `It belongs to ${person}` }, icon('USER', 14, 'who-sign'), h('span', { class: 'cut who-name' }, person));
// A name inside other words, such as the one a message goes to.
const whoMark = (who, text = titleOf(who), person = null) => {
  const look = lookOf(who, person);
  return h('span', { class: `who-mark ${look.paint}`, 'data-tip': who }, whoIcon(look, 14), h('span', { class: 'cut who-name' }, text));
};
