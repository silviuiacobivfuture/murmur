// Machines with different versions: one entry for all, in a colour that neither
// approvals nor problems have, with an icon and words.

// A machine is { name, isThis, human, version, away (since when, null if it is
// online), waits (what waits for it), update }. `update` is null, or one of
//   { is: 'later' }                 it does it when it is back
//   { is: 'running', share, said }  how far it is, without `share` if that is not known
//   { is: 'failed', failure }       with its way out
//   { is: 'asked' }                 its Human was asked
// `choose` gets 'all', 'later', or 'one' or 'ask' with the machine.
function versionList(machines, newest, choose) {
  const reason = blocked();
  const isOpen = (machine) => machine.version !== newest && !machine.human && !(machine.update && machine.update.is !== 'failed');
  const open = machines.filter(isOpen);
  return h('section', { key: 'versions', class: 'notice versions', 'aria-label': 'Different versions' },
    h('div', { class: 'line' }, icon('ARROWS_CLOCKWISE', 20, 'update'),
      h('h2', { class: 'grow heading' }, 'Different versions')),
    note(`The newest is ${newest}. Some things wait until every machine has it.`),
    h('ul', { class: 'version-rows' }, machines.map((machine) => versionRow(machine, newest, choose, reason))),
    h('div', { class: 'line ends wraps' }, button('Not now', () => choose('later'), { id: 'versions-later' }),
      button(`Update all to ${newest}`, () => choose('all'), {
        id: 'versions-all', look: 'primary', icon: 'DOWNLOAD_SIMPLE', blocked: reason || (open.length ? null : 'Nothing is left to update from here'),
      })));
}

function versionRow(machine, newest, choose, reason) {
  const { name, isThis, human, version, away, waits, update } = machine;
  return h('li', { key: name, class: 'version-row' },
    icon(isThis ? 'DESKTOP' : 'LAPTOP', 18),
    h('div', { class: 'line wraps' }, word(name, 'strong'), h('span', { class: 'soft' }, version),
      human && badge('USER', human, 'guest'),
      h('span', { class: 'faint' }, [isThis && 'This machine', away ? `Away for ${away}` : 'Online'].filter(Boolean).join(' · '))),
    versionEnd(machine, newest, choose, reason),
    (waits || update) && h('div', { class: 'lines version-about' },
      waits && h('p', { class: 'small soft' }, `${waits} until ${name} has ${newest}`),
      update && update.is === 'running' && [h('p', { class: 'small' }, update.said), update.share !== undefined && progress(update.share, `Update of ${name}`)],
      update && update.is === 'failed' && failureLines(update.failure)));
}

function versionEnd(machine, newest, choose, reason) {
  const { name, human, version, away, update } = machine;
  if (version === newest) return badge('CHECK', 'Newest', 'good');
  const is = update && update.is;
  if (is === 'running') return badge('HOURGLASS', 'Updating', 'plain');
  if (is === 'later') return badge('CLOCK', 'When it is back', 'plain');
  if (is === 'asked') return badge('CLOCK', `${human} was asked`, 'plain');
  if (human) return button(`Ask ${human} to update`, () => choose('ask', machine), { small: true, blocked: reason, 'aria-label': `Ask ${human} to update ${name}` });
  return button(is === 'failed' ? 'Try again' : 'Update', () => choose('one', machine), {
    small: true, blocked: reason, 'aria-label': `${is === 'failed' ? 'Try again to update' : 'Update'} ${name}`,
    tip: away ? `${name} does it when it is back` : null,
  });
}
