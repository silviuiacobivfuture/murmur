// What the machines of this Human tell about themselves. It is read while somebody
// looks, one question after the other for each machine, and forgotten when the page is
// locked or shows another room.

const LIVE_WAIT = 10000;
// Between two questions where nothing waits for news, and in the list.
const LIVE_PAUSE = 2500;
const LIST_PAUSE = 5000;
// Samples that the graph of the last minutes has.
const MAX_SAMPLES = 150;
// Asking again changes nothing until the machine or the room does.
const MACHINE_LASTING = ['work.pin_needed', 'machine.pin_needed', 'machine.outdated', 'machine.not_yours', LOCKED];

const newGauges = () => ({
  specs: null, live: null, samples: [], points: null, limits: null, warnings: null, warned: 0, failure: null, sign: '', until: 0,
  // What the scan of the disk says, and where the Human is in it.
  disk: null, under: [], diskFailure: null, diskBusy: false,
  ssh: null, sshFailure: null, sshBusy: false,
});
const gauges = { turn: 0, known: new Map(), polls: new Map(), metric: 'cpu', range: 'day', chosen: null, order: null, busiest: null, of: null };

const gaugesOf = (id) => {
  if (!gauges.known.has(id)) gauges.known.set(id, newGauges());
  return gauges.known.get(id);
};
const shownMachine = () => (state.machine ? machineById(state.machine) : null);
const isMine = (machine) => !machine.is_foreign;

function forgetGauges() {
  for (const poll of gauges.polls.values()) poll.abort();
  gauges.polls.clear();
  gauges.known.clear();
  gauges.chosen = null;
}

// Why a machine tells nothing now: what, why and what helps, or null.
function whyNoGauges(machine) {
  if (!isMine(machine)) return 'theirs';
  if (!state.status.pin_set) return 'no pin';
  if (isLocked()) return 'locked';
  return machine.online ? null : 'offline';
}

const gaugeSign = (machine) => JSON.stringify([state.status.pin_set, machine.online, machine.facts && machine.facts.version]);

function isGaugeStuck(machine) {
  const { failure, sign, until } = gaugesOf(hex(machine.id));
  if (!failure) return false;
  return MACHINE_LASTING.includes(failure.code) ? sign === gaugeSign(machine) : Date.now() < until;
}

// Called before every drawing: forgets, starts and stops.
function tendMachines() {
  if (state.view !== 'Machines') gauges.order = null;
  if (state.view !== 'Machine' || gauges.of !== state.machine) Object.assign(gauges, { busiest: null, of: state.machine });
  if (gauges.turn !== here.turn || state.phase === 'unpaired' || isLocked()) {
    forgetGauges();
    // Another room can have other machines.
    if (gauges.turn !== here.turn && state.status && state.view === 'Machine' && !shownMachine()) state.view = 'Machines';
    gauges.turn = here.turn;
  }
  const isSeen = state.phase === 'ready' && state.status && isOnline() && !document.hidden && !isUnattended();
  const looked = !isSeen ? [] : state.view === 'Machines' ? machines() : state.view === 'Machine' ? [shownMachine()] : [];
  const wanted = new Map(looked.filter((machine) => machine && !whyNoGauges(machine) && !isGaugeStuck(machine)).map((machine) => [hex(machine.id), machine]));
  for (const [id, poll] of [...gauges.polls]) {
    if (wanted.has(id)) continue;
    poll.abort();
    gauges.polls.delete(id);
  }
  for (const id of wanted.keys()) if (!gauges.polls.has(id)) followMachine(id);
  const opened = state.view === 'Machine' && wanted.has(state.machine) && gaugesOf(state.machine);
  if (opened) {
    if (!opened.disk && !opened.diskFailure) showDisk(state.machine);
    else if (opened.disk && opened.disk.running && !opened.diskFailure) followScan(state.machine);
    if (!opened.ssh && !opened.sshFailure) lookSsh(state.machine);
  }
}

const askMachine = async (id, topic, stop = null) => {
  const reply = await call('about', { machine: machineById(id).name, about: topic }, 45000, null, stop);
  return Object.values(reply)[0];
};

// With a PIN, another room than the first has one connection for everything.
const gaugeWait = () => (state.view === 'Machine' && isHome() ? LIVE_WAIT : 0);

async function followMachine(id) {
  const poll = new AbortController();
  gauges.polls.set(id, poll);
  const known = gaugesOf(id);
  const isWanted = () => gauges.polls.get(id) === poll;
  while (isWanted()) {
    const isOpen = state.view === 'Machine';
    const wait = known.live ? gaugeWait() : 0;
    try {
      known.specs ||= await askMachine(id, 'specs', poll);
      if (isOpen && !known.points) known.points = await askMachine(id, 'history', poll);
      if (Date.now() - known.warned > MINUTE) takeWarnings(known, await askMachine(id, 'warnings', poll));
      const live = await askMachine(id, { live: { after: known.live ? known.live.number : 0, wait_ms: wait } }, poll);
      if (!isWanted()) return;
      takeLive(known, live);
    } catch (failure) {
      if (!isWanted()) return;
      if (failure.code === LOCKED) state.unlocked = false;
      const machine = machineById(id);
      Object.assign(known, { failure, sign: machine ? gaugeSign(machine) : '', until: Date.now() + 8000 });
      gauges.polls.delete(id);
      draw();
      return;
    }
    draw();
    await pause(wait ? 200 : isOpen ? LIVE_PAUSE : LIST_PAUSE);
  }
}

const takeWarnings = (known, { limits, now: warnings }) => Object.assign(known, { limits, warnings, warned: Date.now() });

function takeLive(known, live) {
  known.failure = null;
  if (known.live && known.live.number === live.number) return;
  known.live = live;
  known.samples = [...known.samples, live].slice(-MAX_SAMPLES);
  // The history has a new point each minute. The page adds it itself.
  const last = known.points && known.points.at(-1);
  if (known.points && (!last || live.at - last.at >= MINUTE)) known.points = [...known.points, pointOf(live)].slice(-1440);
}

async function retryMachine(id) {
  gaugesOf(id).failure = null;
  draw();
}

// "{ is: x }" or "{ missing: why }", as the machine says it.
const valueOf = (known) => (known && known.is !== undefined ? known.is : null);
const MISSING = {
  not_on_this_system: 'this system does not have it', not_told: 'the hardware does not tell it', needs_rights: 'only an administrator can read it',
  failed: 'the system gave an error', needs_pin: 'the room needs a PIN for this',
};
const FAMILIES = { linux: 'Linux', macos: 'macOS', windows: 'Windows' };
// "macOS does not give the temperature", and never a zero.
function missingWords(known, what, specs) {
  const system = (specs && FAMILIES[specs.family]) || 'This system';
  const why = known && known.missing;
  if (why === 'not_on_this_system') return `${system} does not give ${what}`;
  if (why === 'not_told') return `The hardware does not give ${what}`;
  return `No ${what.replace(/^the /, '')}: ${MISSING[why] || 'not available'}`;
}

const perMille = (part, all) => (all ? Math.round((part / all) * 1000) : 0);
const sumOf = (list, get) => list.reduce((sum, one) => sum + get(one), 0);
const hottest = (live) => (valueOf(live.heat) || []).reduce((most, one) => (!most || heatShare(one) > heatShare(most) ? one : most), null);
// How near a sensor is to where its system calls it hot.
const heatShare = ({ now: degrees, high, critical }) => degrees / (critical || high || 1000);
const netSum = (live) => {
  const real = live.nets.filter((net) => net.is_real);
  return { read: sumOf(real, ({ speed }) => speed.read), written: sumOf(real, ({ speed }) => speed.written) };
};
// The disk with the least room, as a share.
const fullest = (live) => live.disks.filter(({ removable, total }) => !removable && total).reduce((most, disk) => (!most || fullShare(disk) > fullShare(most) ? disk : most), null);
const fullShare = ({ total, available }) => perMille(total - available, total);
const swapSum = ({ places }) => ({ total: sumOf(places, ({ total }) => total), used: sumOf(places, ({ used }) => used) });

function pointOf(live) {
  const swap = swapSum(live.swap);
  const heat = hottest(live);
  const full = fullest(live);
  return {
    at: live.at, cpu: live.cpu.all, memory: perMille(live.memory.used, live.memory.total), swap: perMille(swap.used, swap.total), heat: heat && heat.now,
    net: netSum(live), disk: valueOf(live.disk_speed), disk_full: full ? fullShare(full) : 0,
  };
}
