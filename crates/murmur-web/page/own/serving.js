// Which machine serves the page, and which may.
function servingPart() {
  const page = pageNow();
  if (!page || !page.on) return null;
  const { machine: now, picked, machines: all } = page;
  const about = (one) => {
    if (one.never) return 'You do not want the page there';
    if (!one.online) return 'Offline';
    if (one.name === now) return 'Serves the page now';
    return one.able ? 'Can serve the page' : 'Its page cannot start. Run `murmur fix` there';
  };
  const reason = isPending((action) => action.kind === 'web') ? 'Already changing' : null;
  const change = (body, done) => act({ kind: 'web', path: 'web', body, done, failed: 'The machine that serves the page is unchanged' });
  const move = (to) => change({ ask: 'move', to }, to ? `${to} gets the page. This takes some seconds` : 'murmur picks the machine');
  const options = [[null, 'murmur picks', 'It takes one that is always on, if there is one.'], ...all.filter((one) => !one.never).map((one) => [one.name, one.name, about(one)])];
  return block({ key: 'serving' },
    h('div', { class: 'line wraps' }, grow(word('Served by', 'medium'), now ? word(now, 'strong') : faint('No machine now'), faint(picked ? 'you picked it' : 'murmur picked it')),
      menuButton('page-machine', `Machine that serves the page: ${picked || 'murmur picks'}`, picked || 'murmur picks', options, picked || null, move, reason)),
    note('One of your machines serves the page for all of them. If it is gone, another one takes over in about 10 seconds. An open page goes there by itself, with what you wrote.'),
    all.length > 1 && all.map((one) => h('label', { key: `may ${one.name}`, class: 'line permission' },
      h('input', {
        type: 'checkbox', role: 'switch', id: `may-${one.name}`, checked: !one.never, disabled: Boolean(blocked() || reason), 'aria-label': `${one.name} may serve the page`,
        onchange: (event) => {
          change({ ask: 'never', machine: one.name, never: !event.target.checked }, event.target.checked ? `${one.name} may serve the page` : `${one.name} does not serve the page any more`);
          // It shows what is set, and not what was asked for.
          draw();
        },
      }), h('span', { class: 'lines grow' }, word(one.name), h('span', { class: 'small soft' }, withCode(about(one)))))),
    addressLines());
}
