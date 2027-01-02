// The page of one machine: how busy it is, what fills its disks, which agents load it,
// its terminals and its settings. One of another Human shows only its agents.

// Which agents the policy of a machine is for.
const policyReach = ({ agents }) => (agents.length && agents.every((agent) => agent.policy.source === 'agent')
  ? 'for new agents. Each one below has its own, which counts instead'
  : 'for agents without their own');

// The version of a machine, and how its update went.
function versionOf(machine) {
  if (!machine.facts) return machine.online ? word('murmur 0.1.1 or older', 'small warn') : null;
  const version = `murmur ${oneLine(machine.facts.version, 40)}`;
  const update = updateOf(machine);
  if (update === 'running') return word(`${version}, updating`, 'small accent');
  if (update === 'current') return word(`${version}, the newest`, 'small good');
  if (update && update.failed) {
    const { message, why, fix } = update.failed;
    return word(`${version}. Update failed: ${oneLine(message, 120)}`, 'small bad', clean(`${message}\n${why}\n${fix}`));
  }
  return word(version, 'small soft');
}

function machinePage() {
  const machine = shownMachine();
  if (!machine) return [backHead('Machine'), empty('DESKTOP', 'This machine left the room', 'Its agents and messages are in the history.', button('All machines', () => openView('Machines')))];
  const known = gaugesOf(hex(machine.id));
  const { name } = machine;
  if (!isMine(machine)) {
    return [backHead(name, stateWords(machine), humanBadge(machine), machineMenu(machine)),
      column('machine', WIDEST, note(`Only ${otherOf(machine)} sees how busy this machine is.`), theirAgents(machine))];
  }
  const warned = known.warnings || [];
  // Why most parts are empty is said once, in the first one.
  const isQuiet = !known.live && noGauges(machine);
  return [
    backHead(name, stateWords(machine), button('Log', () => openLog(machine.online ? 'events' : 'machines', name), { icon: 'CLOCK', bareIcon: isPhone(), tip: 'What murmur did on this machine' }), machine.online && !isQuiet && button('Terminal', () => jumpTo('machine', 'terminal'), { icon: 'KEYBOARD', bareIcon: isPhone() }), machineMenu(machine)),
    sections('machine', name, [
      // First while something waits, and else among the last ones.
      movedInShort(machine) && ['moved', 'WARNING', 'After the update', () => movedPart(machine)],
      ['load', 'LIGHTNING', 'Load', () => loadPart(machine, known, warned)],
      ['disk', 'STACK', 'Disk', () => gated(machine, () => lateView(diskScript, 'diskPart', machine))],
      ['agents', 'ROBOT', 'Agents and programs', () => agentsOn(machine, known)],
      ['terminal', 'KEYBOARD', 'Terminal', () => gated(machine, () => terminalPart(machine))],
      ['about', 'DESKTOP', 'What it is', () => specsPart(machine, known)],
      movedOf(machine) && !movedInShort(machine) && ['moved', 'CHECK_CIRCLE', 'After the update', () => movedPart(machine)],
      ['settings', 'GEAR', 'Settings', () => settingsPart(machine, known)],
    ].filter((part) => part && (!isQuiet || ['load', 'agents', 'moved', 'settings'].includes(part[0])))),
  ];
}

const backHead = (title, about, ...more) => h('header', { class: 'line head' }, iconButton('ARROW_LEFT', 'Back', goBack, { tip: 'Back (Esc)' }),
  h('div', { class: 'lines grow' }, h('h1', { class: 'cut title' }, title), about && h('p', { class: 'small soft cut' }, about)), ...more);

const stateWords = (machine) => [machine.online ? 'Online' : 'Offline', machine.is_this && 'serves this page', machine.facts && `murmur ${oneLine(machine.facts.version, 40)}`].filter(Boolean).join(' · ');

// Why there is nothing to see, with the way on. Null if there is something.
function noGauges(machine) {
  const { failure } = gaugesOf(hex(machine.id));
  const { name } = machine;
  switch (whyNoGauges(machine)) {
    case 'locked': return h('div', { class: 'block' }, badge('LOCK', 'Locked', 'plain'), note('Names of files and programs can say much, so this needs your PIN.'), line(button('Unlock', () => openOverlay(pinPrompt('unlock')), { icon: 'LOCK_OPEN', look: 'primary', blocked: blocked() })));
    case 'no pin': return h('div', { class: 'block' }, badge('LOCK_OPEN', 'No PIN', 'warn'), note('This page shows how busy a machine is only in a room with a PIN. In murmur on that machine you see it without one.'),
      line(button('Set a PIN', () => openOverlay(pinPrompt('set')), { icon: 'LOCK', look: 'primary', blocked: blocked() || (guest() && 'Only possible in a room of yours') })));
    case 'offline': return h('div', { class: 'block' }, badge('WIFI_SLASH', 'Offline', 'plain'), note(`${name} cannot be reached now. Switch it on, and this page goes on by itself.`));
    default:
  }
  if (!failure) return null;
  if (failure.code === 'machine.outdated') return h('div', { class: 'block' }, badge('WARNING', 'Needs a newer murmur', 'warn'), note(`murmur on ${name} is too old to tell about itself.`), line(updateButton(machine)), tooOld(machine));
  return h('div', { class: 'block', role: 'alert' }, failureLines(failure), line(button('Try again', () => retryMachine(hex(machine.id)), { id: 'gauges-again', icon: 'ARROWS_CLOCKWISE', blocked: blocked() })));
}
const gated = (machine, make) => noGauges(machine) || make();

function loadPart(machine, known, warned) {
  const none = noGauges(machine);
  if (!known.live) return none || loadGhost(known);
  return [
    none && h('div', { key: 'none', class: 'lines' }, none, note(`These values are from ${exactTime(known.live.at)}.`)),
    warned.length > 0 && h('div', { key: 'warned', class: 'lines', role: 'status' }, warned.map((warning) => h('p', { key: `${warning.kind} ${warning.about}`, class: 'line top warn' }, icon('WARNING', 18, 'own'), h('span', { class: 'medium' }, warningWords(warning))))),
    gaugeTabs(known, Boolean(none)),
    graphOf(known, Boolean(none)),
    detailsOf(known),
  ];
}

// What the chosen value is made of: cores, sensors, nets or places of the swap.
function detailsOf(known) {
  const { live } = known;
  const entry = (name, value, about) => h('div', { key: name, class: 'line facet' }, h('span', { class: 'grow breaks' }, oneLine(name, 80), about && h('span', { class: 'small soft' }, ` ${about}`)), h('span', { class: 'medium' }, value));
  const list = (title, lines) => lines.length > 0 && h('div', { key: 'details', class: 'lines facets' }, h('h3', { class: 'medium' }, title), lines);
  const load = valueOf(live.cpu.load);
  switch (gauges.metric) {
    case 'cpu': return h('div', { key: 'details', class: 'lines facets' }, live.cpu.cores.length > 1 && [h('h3', { class: 'medium' }, 'Each thread'),
      h('div', { class: 'cores', role: 'img', 'aria-label': `The busiest of ${live.cpu.cores.length} threads is at ${percent(Math.max(...live.cpu.cores))}` }, live.cpu.cores.map((core) => h('span', { class: 'core' }, h('span', { css: { height: `${Math.max(2, core / 10)}%` } }))))],
    load && entry('Average load', load.map((one) => (one / 100).toFixed(2)).join(', '), 'over 1, 5 and 15 minutes'));
    case 'memory': return list('In detail', [entry('Available', size(live.memory.available), 'to programs'), valueOf(live.memory.cached) !== null && entry('Cache', size(valueOf(live.memory.cached)), 'files kept to be quick'),
      valueOf(live.memory.stalled) !== null && entry('Waited for memory', percent(valueOf(live.memory.stalled)), 'of the time')].filter(Boolean));
    case 'swap': return list('Places', live.swap.places.map((place, index) => entry(`${SWAPS[place.kind] || 'Swap'} ${index + 1}`, `${size(place.used)} of ${size(place.total)}`)));
    case 'heat': return list('Sensors', [...valueOf(live.heat) || []].sort((a, b) => b.now - a.now).slice(0, 12).map((one) => entry(one.name, degrees(one.now), one.high ? `hot from ${degrees(one.high)}` : '')));
    case 'full': return list('Disks', live.disks.map((disk) => entry(disk.place, percent(fullShare(disk)), `${size(disk.available)} free of ${size(disk.total)}`)));
    case 'net': return list('Networks', live.nets.filter((net) => net.is_real || net.speed.read + net.speed.written > 0).map((net) => entry(net.name, speed(net.speed.read + net.speed.written), net.is_real ? '' : 'virtual')));
    default: return null;
  }
}

// Moves one to another room, and brings those in that murmur does not know yet. Both are
// done in the sheets that are there for it.
const moreAgents = (machine) => h('div', { key: 'more', class: 'line wraps' },
  machine.agents.length > 0 && menuButton('move-from', 'Move an agent of this machine to another room', 'Move an agent', machine.agents.map((agent) => [`${agent.name}@${machine.name}`, titleOfAgent(agent), agent.name]), null,
    (who) => withScript(mapScript, ({ openMove }) => openMove(who))),
  machine.agents.length > 0 && button('New agent', () => startAgent({ machine: machine.name }), { icon: 'PLUS', blocked: blocked() || (machine.online ? null : `${machine.name} is offline`) }),
  machine.agents.length > 0 && button('Add Claude sessions', () => withScript(lazy, ({ membersEdit }) => openWithPin(membersEdit(machine.name))), { id: 'add-claudes', icon: 'ROBOT', blocked: blocked() || (machine.online ? null : `${machine.name} is offline`) }));

// Agents with what they and their programs use, and the largest programs.
function agentsOn(machine, known) {
  const { live, specs } = known;
  const isComing = !live && !noGauges(machine);
  const loads = new Map(((live && valueOf(live.agents)) || []).map((load) => [load.agent, load]));
  const programs = live && valueOf(live.processes);
  return [
    machine.agents.length ? h('div', { key: 'agents', class: 'rows' }, machine.agents.map((agent) => agentSettings(machine, agent, loads.get(agent.name), isComing)))
      : [note('No agent of this room is on this machine.'), beginAgent(machine)],
    live && live.agents.missing && note(missingWords(live.agents, 'the load of agents', specs)),
    moreAgents(machine),
    isComing && programsGhost(),
    live && h('div', { key: 'programs', class: 'lines facets' }, h('h3', { class: 'medium' }, 'Largest programs'), programs
      ? programs.slice(0, 10).map((program) => h('div', { key: program.id, class: 'line facet' }, h('span', { class: 'grow breaks' }, oneLine(program.name, 60), program.agent && h('span', { class: 'small agent' }, ` ${program.agent}`)),
        h('span', { class: 'medium amount' }, percent(program.cpu)), h('span', { class: 'soft amount' }, size(program.memory))))
      : note(missingWords(live.processes, 'the programs', specs))),
  ];
}

function specsPart(machine, known) {
  if (!known.specs) return noGauges(machine) || ghost('specs', ASKING, factsOfSpecs(sampleSpecs));
  return factsOfSpecs(known.specs);
}

function factsOfSpecs(specs) {
  const said = (value, what) => (value && value.is !== undefined ? oneLine(String(value.is), 120) : missingWords(value, what, specs));
  const started = valueOf(specs.started);
  const cores = valueOf(specs.cores);
  const gpus = valueOf(specs.gpus);
  const kinds = { ssd: 'SSD', hdd: 'hard disk' };
  return h('dl', { class: 'facts-of' }, [
    ['System', [said(specs.system, 'the system'), valueOf(specs.version)].filter(Boolean).join(' ')],
    ['Kernel', `${said(specs.kernel, 'the kernel')}, ${oneLine(specs.architecture, 40)}`],
    ['Model', said(specs.model, 'the model')],
    ['Processor', `${said(specs.cpu, 'the processor')}, ${[cores && plural(cores, 'core', 'cores'), plural(specs.threads, 'thread', 'threads')].filter(Boolean).join(', ')}`],
    ['Memory', size(specs.memory)],
    ['Graphics card', gpus ? gpus.map((gpu) => oneLine(gpu, 80)).join(', ') || 'None' : missingWords(specs.gpus, 'the graphics card', specs)],
    ...specs.disks.map((disk) => [`Disk ${oneLine(disk.place, 60)}`, [size(disk.total), kinds[disk.kind], oneLine(disk.file_system, 30), disk.removable && 'can be taken out'].filter(Boolean).join(', ')]),
    ['Running', started ? `for ${span(started)}` : missingWords(specs.started, 'the start', specs)],
  ].map(([name, value]) => h('div', { key: name }, h('dt', { class: 'soft' }, name), h('dd', null, value))));
}

const shares = (now, ...others) => [...new Set([0, ...others, now])].sort((a, b) => a - b).map((share) => [share, null, share ? percent(share) : 'Off']);

// Which share is left when murmur warns: one of the usual ones, or another one from 1 to 90 %.
function shareChoice(known, id, current, usual, choose) {
  const typed = (known.typedShares ||= {})[id];
  const isOther = typed !== undefined;
  const set = (share) => {
    delete known.typedShares[id];
    choose(share);
  };
  const other = () => {
    known.typedShares[id] = '';
    wantFocus(`${id}-typed`);
    draw();
  };
  const percents = /^\s*(\d{1,2})\s*%?\s*$/.exec(typed || '');
  const share = percents && Number(percents[1]) >= 1 && Number(percents[1]) <= 90 ? Number(percents[1]) * 10 : null;
  return h('div', { class: 'lines' }, segmented(id, [...shares(current, ...usual), ['other', null, 'Other']], isOther ? 'other' : current, (chosen) => (chosen === 'other' ? other() : set(chosen))),
    isOther && checkedField(`${id}-typed`, 'Percent', typed, (value) => { known.typedShares[id] = value; }, { hint: '1 to 90', inputmode: 'numeric', maxlength: 4 }),
    isOther && line(button('Warn at this share', () => set(share), { id: `${id}-set`, blocked: blocked() || (share ? null : 'Write a number from 1 to 90') })));
}

// Why the button for its update is off, with the way that works once.
const tooOld = (machine) => machine.online && !machine.facts && h('div', { key: 'too old', class: 'lines' },
  note(`This murmur cannot be updated from here. Run this command on ${machine.name} once. Later versions update from here.`), commandLine('murmur update'));

function settingsPart(machine, known) {
  const current = machinePolicy(machine);
  const label = current === undefined ? 'Choose' : (current ? look('policy', current).word : 'Default (Ask)');
  const limits = known.limits || sampleLimits;
  const id = hex(machine.id);
  // Never with the invented ones, which only keep the room.
  const set = (more) => known.limits && act({
    kind: 'gauge-limits', machine: machine.name, path: 'about', body: { machine: machine.name, about: { set_warnings: { ...limits, ...more } } }, patience: 45000, after: (reply) => takeWarnings(gaugesOf(id), reply.warnings),
  });
  const setting = (name, about, control) => h('div', { key: name, class: 'line wraps setting' }, h('div', { class: 'lines grow' }, h('span', { class: 'medium' }, name), h('span', { class: 'small soft' }, about)), control);
  return [
    !machine.online && badge('WIFI_SLASH', 'Offline. Changes apply when it is back', 'plain'),
    h('div', { key: 'policy', class: 'line wraps setting' }, h('div', { class: 'lines grow' }, word('Receive policy', 'medium'), h('span', { class: 'small soft' }, policyReach(machine))), policyWaiting(machine, null), policyButton(machine, null, current, label)),
    !machine.is_foreign && latePart(limitsScript, 'timedLines', { machine: machine.name }),
    setting('Version', versionOf(machine) || 'Not known while it is offline', updateButton(machine)),
    tooOld(machine),
    machine.is_this && rooms().length > 0 && note(inRooms()),
    waitingLines(machine),
    !noGauges(machine) && (known.limits ? block : (_, ...kids) => ghost('limits', ASKING, kids))({ key: 'limits' }, h('h3', { class: 'medium' }, 'Warn me'),
      setting('When a disk is almost full', `Less than this is free, and less than ${size(limits.disk_bytes)}.`, shareChoice(known, 'limit-disk', limits.disk, [50, 100, 200], (disk) => set({ disk }))),
      setting('When little memory is left', 'Less than this is available.', shareChoice(known, 'limit-memory', limits.memory, [50, 100], (memory) => set({ memory }))),
      setting('When it is too hot', 'A sensor is as hot as the system allows.', segmented('limit-heat', [[true, null, 'On'], [false, null, 'Off']], limits.heat, (heat) => set({ heat })))),
    !noGauges(machine) && afarPart(machine),
    !machine.is_this && lateView(backupScript, 'lostLine', machine),
  ];
}

Object.assign(CARD_TEXTS, { 'gauge-limits': [({ machine }) => `The warnings of ${machine} are unchanged`, ({ machine }) => `The warnings of ${machine} are changed`] });

// What the page needs of these screens.
machinesScript.made = { machinesView, machinePage, permitSheet, offerPart, toldPart, tendMachines, restartAgent, dismissAgent, ownPart, askMachine, gaugesOf, gauges, fullShare, sumOf, ASKING, sampleLive, percent };
