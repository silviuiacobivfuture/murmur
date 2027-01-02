// Each value of a machine: how it is called, what it is now, and how the graph draws it.

const percent = (tenths) => `${Math.round(tenths / 10)} %`;
const degrees = (tenths) => `${Math.round(tenths / 10)} °C`;
const speed = (bytes) => `${size(bytes)}/s`;
const SWAPS = { swap: 'Swap', zram: 'Swap (zram)', page_file: 'Page file' };
const CHARGING = { charging: 'charging', discharging: 'on battery', full: 'full', idle: 'plugged in, not charging' };
const has = (known, kind) => ((known.warnings || []).some((warning) => warning.kind === kind) ? 'warn' : null);
const nearHeat = ({ now: at, high, critical }) => (critical && at >= critical ? 'bad' : high && at >= high ? 'warn' : null);

// `now` gives { share, text, about, tone, or missing }. `text` is short, for the middle
// of a gauge. `point` is the value in the history, and `top` the end of the axis.
const METRICS = [
  {
    id: 'cpu', name: 'Processor', word: percent, point: ({ cpu }) => cpu, top: () => 1000,
    now: ({ live, specs }) => ({
      share: live.cpu.all, text: percent(live.cpu.all),
      about: [specs && plural(specs.threads, 'thread', 'threads'), valueOf(live.cpu.megahertz) && `${(valueOf(live.cpu.megahertz) / 1000).toFixed(1)} GHz`].filter(Boolean).join(', '),
    }),
  },
  {
    id: 'memory', name: 'Memory', word: percent, point: ({ memory }) => memory, top: () => 1000,
    limit: ({ limits }) => limits && limits.memory > 0 && { at: 1000 - limits.memory, text: `Warns at ${percent(1000 - limits.memory)}` },
    now: (known) => {
      const { memory } = known.live;
      const pressure = valueOf(memory.pressure);
      return {
        share: perMille(memory.used, memory.total), text: percent(perMille(memory.used, memory.total)), about: `${size(memory.used)} of ${size(memory.total)}`,
        tone: pressure === 'critical' ? 'bad' : pressure === 'warning' ? 'warn' : has(known, 'memory_short'),
      };
    },
  },
  {
    id: 'swap', name: 'Swap', named: ({ live }) => SWAPS[live.swap.kind] || 'Swap', word: percent, point: ({ swap }) => swap, top: () => 1000,
    now: ({ live }) => {
      const { total, used } = swapSum(live.swap);
      return total ? { share: perMille(used, total), text: percent(perMille(used, total)), about: `${size(used)} of ${size(total)}` } : { missing: `No ${(SWAPS[live.swap.kind] || 'Swap').toLowerCase()} is set up` };
    },
  },
  {
    id: 'heat', name: 'Temperature', word: degrees, point: ({ heat }) => heat, top: ({ live }) => {
      const most = live && hottest(live);
      return Math.max(1000, (most && (most.critical || most.high)) || 0);
    },
    limit: ({ live }) => {
      const most = live && hottest(live);
      return most && most.high && { at: most.high, text: `Hot from ${degrees(most.high)}` };
    },
    now: ({ live, specs }) => {
      const most = hottest(live);
      return most ? { share: Math.round(1000 * Math.min(1, heatShare(most))), text: degrees(most.now), about: oneLine(most.name, 40), tone: nearHeat(most) } : { missing: missingWords(live.heat.missing ? live.heat : { missing: 'not_told' }, 'the temperature', specs) };
    },
  },
  {
    id: 'full', name: 'Disk space', word: percent, point: (point) => point.disk_full, top: () => 1000,
    now: (known) => {
      const disk = fullest(known.live);
      return disk ? { share: fullShare(disk), text: percent(fullShare(disk)), about: `${size(disk.available)} free on ${oneLine(disk.place, 40)}`, tone: has(known, 'disk_full') } : { missing: 'No disk was found' };
    },
  },
  {
    id: 'battery', name: 'Battery', hides: ({ specs, live }) => !(specs ? specs.has_battery : valueOf(live.battery)), word: percent, point: null,
    now: ({ live, specs }) => {
      const battery = valueOf(live.battery);
      return battery ? {
        share: battery.charge, text: percent(battery.charge), tone: battery.state === 'discharging' && battery.charge < 150 ? 'warn' : null,
        about: [CHARGING[battery.state], valueOf(battery.health) && `health ${percent(valueOf(battery.health))}`].filter(Boolean).join(', '),
      } : { missing: missingWords(live.battery, 'the battery', specs) };
    },
  },
  {
    id: 'net', name: 'Network', word: speed, point: ({ net }) => net.read, second: ({ net }) => net.written, names: ['Received', 'Sent'], top: null,
    now: ({ live }) => {
      const both = netSum(live);
      return { text: speed(both.read + both.written), about: `${speed(both.read)} in, ${speed(both.written)} out` };
    },
  },
  {
    id: 'speed', name: 'Disk speed', word: speed, point: ({ disk }) => disk && disk.read, second: ({ disk }) => disk && disk.written, names: ['Read', 'Written'], top: null,
    now: ({ live, specs }) => {
      const both = valueOf(live.disk_speed);
      return both ? { text: speed(both.read + both.written), about: `${speed(both.read)} read, ${speed(both.written)} written` } : { missing: missingWords(live.disk_speed, 'the disk speed', specs) };
    },
  },
];
const metricName = (metric, known) => (metric.named && known.live ? metric.named(known) : metric.name);
const metricsOf = (known) => METRICS.filter(({ hides }) => !hides || !hides(known));

// What is wrong there, with what helps. The machine decides it, from its limits.
const HOT_PARTS = ['Graphics card', 'Processor', 'Disk', 'Battery', 'Memory'];
function hotWords({ about, heat, limit }) {
  const name = oneLine(about, 60);
  const known = HOT_PARTS.includes(name) ? name.toLowerCase() : name === 'Wi-Fi card' && name;
  const part = known ? `The ${known}` : `A part${name ? ` (${name})` : ''}`;
  return `${part} is too hot${heat == null ? '' : `: ${degrees(heat)}${limit == null ? '' : ` (limit ${degrees(limit)})`}`}`;
}
function warningWords(warning) {
  const { kind, about, since } = warning;
  const text = { disk_full: `The disk ${oneLine(about, 60)} is almost full`, too_hot: hotWords(warning), memory_short: 'Little memory is left', no_notices: 'It cannot show notifications' }[kind] || 'Something needs a look';
  return `${text}, for ${span(since)}`;
}
