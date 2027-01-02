// Gives something another name, with the rules for names while it is typed.

// `about` has a title, what it is (see `checkName`), its name now, the names
// that are taken, help (gets the new name) and save, and optionally leads, label,
// is (whether it is still there), and replaces (whether the new name replaces something).
const nameEdit = (about) => ({ kind: 'rename', name: about.now || '', taken: [], ...about });

function renameView(overlay) {
  const { title, what, now, taken, leads, label = 'Rename', help, save, is = () => true, aboutLabel, replaces = () => false } = overlay;
  if (!is()) return null;
  const { code, says, free, name } = checkName(what, overlay.name, { taken, now, leads });
  const reason = blocked() || says || null;
  const finish = (then) => () => {
    state.overlay = null;
    draw();
    then(name, (overlay.about || '').trim());
  };
  overlay.submit = () => { if (!reason) finish(save)(); };
  return [
    overlayTitle(title),
    checkedField('new-name', what === 'template' ? 'Name' : 'New name', overlay.name, (value) => { overlay.name = value; },
      { wrong: code && !['name.same', 'name.empty'].includes(code) ? { what: says, instead: free } : null, help: help(name || overlay.name.trim() || 'NAME') }),
    aboutLabel && checkedField('new-about', aboutLabel, overlay.about || '', (value) => { overlay.about = value; }, { help: 'You can leave it empty.' }),
    overlayButtons(button(replaces(overlay.name.trim()) ? 'Replace' : label, overlay.submit, { look: 'primary', blocked: reason })),
  ];
}

const rename = (machine) => nameEdit({
  title: `Rename ${machine.name}`, what: 'machine', now: machine.name, is: () => machineById(hex(machine.id)),
  taken: machines().map(({ name }) => name), help: (name) => `Its agents become agent@${name}`,
  save: (name) => act({ kind: 'rename', from: machine.name, to: name, path: 'machine', body: { machine: machine.name, name } }),
});

// What can be done with an agent or a group besides writing to it. The entries are in
// `chat/menu.js`, for the button as well as for the menu at the pointer.
const talkMenu = (who) => dotsButton('talk-menu', `More for ${who}`, () => openTalkMenu(who));
const openTalkMenu = (who, place = null) => withScript(chat, ({ talkEntries }) => {
  // At the pointer a second press opens it there, and does not close it.
  if (place) state.menu = null;
  toggleMenu({ ...menuOf(place ? 'talk-context' : 'talk-menu', `More for ${who}`, talkEntries(who)), title: () => menuTitle(who), ...place });
});

const menuTitle = (who) => h('div', { key: 'title', class: 'menu-title line' }, whoMark(who), ownerMark(lookOf(who)));

// Whether the Human took a conversation away, and nothing was written since.
function isTakenAway(who) {
  const removed = (state.status.removed_talks || []).find((one) => one.with === who);
  const last = (sorted.byName.get(who) || []).at(-1);
  return Boolean(removed) && !(last && earlier(removed.at, last.item.timestamp) < 0);
}
