// What stands on the page of a machine before its first values are there: the same parts,
// drawn with invented values that nobody sees. So nothing moves when the real ones come.

const SOME = 1e9;
const sampleSpeed = { read: SOME, written: SOME };
const sampleLive = () => ({
  number: 0, at: now(),
  cpu: { all: 0, cores: [0, 0], load: { is: [0, 0, 0] }, megahertz: { is: 1000 } },
  memory: { total: SOME, used: SOME, available: SOME, cached: { is: SOME }, stalled: {}, pressure: {} },
  swap: { kind: 'swap', places: [{ kind: 'swap', total: SOME, used: SOME }] },
  heat: { is: [{ name: 'Processor', now: 500 }] }, battery: {},
  disks: [{ place: '/', total: SOME, available: SOME }], nets: [{ name: 'net', is_real: true, speed: sampleSpeed }], disk_speed: { is: sampleSpeed },
  agents: { is: [] }, processes: { is: [] },
});

// What is known, with invented values in place of those that did not come yet.
function sampleOf(known) {
  const live = sampleLive();
  const points = [{ ...pointOf(live), at: live.at - HOUR }, pointOf(live)];
  return { ...known, live, points, samples: [{ ...live, at: live.at - MINUTE }, live] };
}

const ASKING = 'Asking the machine';
const loadGhost = (known) => {
  const sample = sampleOf(known);
  return ghost('load', ASKING, gaugeTabs(sample, true), graphOf(sample, true), detailsOf(sample));
};
const sampleSpecs = { system: { is: 'Linux' }, version: {}, kernel: { is: '1' }, architecture: 'x', model: { is: 'x' }, cpu: { is: 'x' }, cores: { is: 1 }, threads: 1, memory: SOME, gpus: { is: ['x'] }, disks: [{ place: '/', total: SOME, kind: 'ssd', file_system: 'x' }], started: { is: 1 }, family: 'linux' };
// Most computers have more than ten programs, and ten are listed.
const programsGhost = () => ghost('programs', ASKING, h('div', { class: 'lines facets' }, h('h3', { class: 'medium' }, 'Largest programs'),
  Array.from({ length: 10 }, (_, index) => h('div', { key: index, class: 'line facet' }, '\u00a0'))));
const sampleLimits = { disk: 100, disk_bytes: 50 * SOME, memory: 50, heat: true };
