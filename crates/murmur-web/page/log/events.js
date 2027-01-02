// The records of all own machines together, newest first. One opens in place.

function passwordPart() {
  const { failure, isOpening, password } = logs;
  const reason = blocked() || (isOpening ? 'Opening the log' : !password && 'Enter your murmur password first');
  const submit = () => { if (!reason) openRecords(); };
  return h('div', { key: 'password', class: 'log-open' },
    failure && failure.isOver
      ? note('The log was closed, because nobody used it for 15 minutes or because murmur started again. Enter your password to open it again.')
      : note('The log says much about you and your work. So it asks for your murmur password each time that you open it.'),
    field('log-password', 'Murmur password', password, (value) => { logs.password = value; }, { type: 'password', onkeydown: (event) => { if (event.key === 'Enter') submit(); } }),
    failure && !failure.isOver && h('div', { key: 'failure', role: 'alert' }, failureLines(failure)),
    line(button('Open the log', submit, { id: 'log-open', look: 'primary', icon: 'LOCK_OPEN', blocked: reason })),
    note('Machines and Connections need no password.'));
}

const chosenName = (options, current) => (options.find(([value]) => value === current) || options[0])[1];

function filterLine() {
  const { filter } = logs;
  // Each answer adds its machines: with a filter it is about one only.
  for (const machine of [filter.machine, ...logs.list.machines.map((one) => one.machine)]) if (machine) logs.names.add(machine);
  const choices = [
    ['machine', 'Machine', [['', 'All machines', null], ...[...logs.names].sort().map((name) => [name, name, null])]],
    ['part', 'Part', [['', 'All parts', null], ...Object.entries(PARTS_OF_LOG).map(([value, name]) => [value, name, null])]],
    ['level', 'Severity', SEVERITIES],
    ['time', 'Time', TIMES.map(([value, name, about]) => [value, name, about])],
  ];
  return h('div', { key: 'filters', class: 'line wraps log-filters' },
    choices.map(([name, label, options]) => menuButton(`log-${name}`, `${label}: ${chosenName(options, filter[name])}`, chosenName(options, filter[name]), options, filter[name], (value) => setFilter(name, value))),
    h('div', { class: 'grow log-search' }, field('log-search', 'Search the log', filter.text, (value) => setFilter('text', value), { icon: 'MAGNIFYING_GLASS', type: 'search' })));
}

function recordRow(entry, list) {
  const { key, machine, record, at: when } = entry;
  const isChosen = list.chosen === key;
  const [glyph, tone, severity] = levelOf(record.level);
  const text = `${clean(record.text)}${record.times > 1 ? ` (${record.times} times)` : ''}`;
  const toggle = () => {
    list.chosen = isChosen ? null : key;
    draw();
  };
  return h('div', { key, class: `log-entry ${isChosen ? 'open' : ''} ${logs.around && logs.around.key === key ? 'meant' : ''}` },
    h('button', { type: 'button', id: `event-${key}`, class: 'log-row', 'data-item': '', 'aria-expanded': String(isChosen), onclick: toggle },
      h('span', { class: 'log-time faint', 'data-tip': exact(when) }, secondOf(when)), icon(glyph, 18, tone, severity), h('span', { class: 'hidden' }, severity),
      word(machine, 'log-machine'), word(partOfLog(record.part), 'log-part faint'),
      h('span', { class: 'log-text' }, text, h('span', { class: 'log-of faint' }, `${machine} · ${partOfLog(record.part)}`))),
    isChosen && recordPart(entry));
}

function recordPart(entry) {
  const { record, at: when } = entry;
  const copy = () => copyText(forAgent(entry), 'Copied for an agent');
  const facts = [exact(when), record.code && `Code ${record.code}`, record.peer && `About ${record.peer}`, record.room && `Room ${record.room}`].filter(Boolean);
  return h('div', { key: 'more', class: 'log-more' },
    h('p', null, h('b', null, 'Why: '), record.why ? withCode(clean(record.why)) : NOT_KNOWN),
    h('p', null, h('b', null, 'What to do: '), record.fix ? withCode(clean(record.fix)) : record.level === 'info' || record.level === 'detail' ? 'Nothing. This is only information.' : record.code ? withCode(`${NOT_KNOWN}. Type \`murmur explain ${clean(record.code)}\` in a terminal.`) : NOT_KNOWN),
    h('p', { class: 'faint' }, facts.join(' · ')),
    h('div', { class: 'line wraps' }, !logs.around && button('What happened around it', () => showAround(entry), { icon: 'CLOCK' }), button('Copy for an agent', copy, { icon: 'COPY' })),
    state.status.log_closed && note('Agents may not read the log. So an agent gets only this text. You can change that in the settings.'));
}

// The machines that did not tell all, in words.
function awayLines(list) {
  return list.machines.filter(({ why }) => why).map(({ machine, why }) => h('div', { key: `away ${machine}`, class: 'line log-away' }, icon('WIFI_SLASH', 18, 'warn'),
    h('div', { class: 'lines grow' }, h('p', { class: 'medium' }, `${machine} does not answer`), h('p', { class: 'small soft' }, withCode(`${sentence(clean(why.why))}. Only its warnings and errors are here, which this machine kept.`))),
    button('Why?', () => aim('machines'), { small: true, 'aria-label': `Why does ${machine} not answer?` })));
}

function aroundLine() {
  const { at: when } = logs.around;
  return h('div', { key: 'around', class: 'line wraps log-around' }, icon('CLOCK', 18, 'accent'), h('p', { class: 'grow' }, `What all machines did from ${secondOf(when - AROUND)} to ${secondOf(when + AROUND)}`),
    button('Back to all events', leaveAround, { id: 'log-back', icon: 'ARROW_LEFT' }));
}

function nothingFound() {
  const { machine, part, level, time, text } = logs.filter;
  const isFiltered = machine || part || text.trim() || level !== 'info' || time !== 'day';
  if (!isFiltered) return empty('CLOCK', 'Nothing logged yet', 'murmur writes here what it does and what fails. Nothing happened in the last 24 hours.');
  return empty('MAGNIFYING_GLASS', 'No record fits', 'Choose another filter or a longer time.', button('Show everything', () => {
    Object.assign(logs.filter, { machine: '', part: '', level: 'info', time: 'all', text: '' });
    setFilter('time', 'all');
  }));
}

function recordsPart() {
  const list = listNow();
  if (!list.isLoaded) return list.failure ? failedPart(list.failure, readNewest) : waitFor('Reading the log of each machine');
  const entries = shownRecords(list);
  const rows = [];
  let day = null;
  for (const entry of entries) {
    const name = dayOf(entry.at);
    if (name !== day && !(day === null && isToday(entry.at))) rows.push(h('h2', { key: `day ${name}`, class: 'small soft log-day' }, name));
    day = name;
    rows.push(recordRow(entry, list));
  }
  const fresh = list.held.size;
  return [
    awayLines(list),
    (fresh > 0 || list.isBehind) && h('div', { key: 'held', class: 'log-held' }, button(list.isBehind ? 'Show the new events' : `Show ${plural(fresh, 'new event', 'new events')}`, list.isBehind ? readNewest : showHeld, { id: 'log-new', icon: 'ARROW_UP' })),
    h('div', { key: 'records', class: 'log-list', role: 'region', 'aria-label': 'Events' }, rows),
    !entries.length && list.isEnd && nothingFound(),
    list.failure ? failedPart(list.failure, () => { list.failure = null; readOlder(); })
      : !list.isEnd ? h('div', { key: 'older', class: 'line' }, button(list.busy ? 'Reading older events' : 'Show older events', readOlder, { id: 'log-older', blocked: list.busy && 'This usually takes a moment' }))
        : entries.length > 0 && h('p', { key: 'end', class: 'faint' }, 'There is nothing older with these filters.'),
  ];
}

const failedPart = (failure, again) => h('div', { key: 'failed', class: 'block', role: 'alert' }, failureLines(failure), line(button('Try again', again, { icon: 'ARROWS_CLOCKWISE' })));

function eventsPart() {
  if (!logs.isOpen) return passwordPart();
  return [logs.around ? aroundLine() : filterLine(), recordsPart()];
}

// Older ones come before the end is reached.
function onLogScroll({ target }) {
  if (logs.tab === 'events' && target.scrollHeight - target.scrollTop - target.clientHeight < 600) readOlder();
  if (target.scrollTop <= 8 && logs.list.held.size && !logs.around && !logs.list.chosen) showHeld();
}
