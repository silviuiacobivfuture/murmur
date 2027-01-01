// What stands on the page of a machine before its first values are there: the same parts,
// drawn with invented values that nobody sees. So nothing moves when the real ones come.

const SOME = 1e9;
const sampleDisks = [{ place: '/', total: SOME, available: SOME, file_system: '' }];
const speeds = { read: SOME, written: SOME };
const sampleLive = () => ({
  at: now(), cpu: { all: 0, cores: [0, 0], load: { is: [0, 0, 0] }, megahertz: { is: 1000 } },
  memory: { total: SOME, used: SOME, available: SOME, cached: { is: SOME } },
  swap: { kind: 'swap', places: [{ kind: 'swap', total: SOME, used: SOME }] },
  heat: { is: [{ name: 'Processor', now: 500 }] }, disks: sampleDisks, nets: [{ name: 'net', is_real: true, speed: speeds }], disk_speed: { is: speeds },
});

// What is known, with invented values in place of those that did not come yet.
function sampleOf(known) {
  const live = sampleLive();
  return { ...known, live, points: [pointOf(live)], samples: [live] };
}

const ASKING = 'Asking the machine';
const loadGhost = (known) => {
  const sample = sampleOf(known);
  return ghost('load', ASKING, gaugeTabs(sample, true), graphOf(sample, true), detailsOf(sample));
};
const sampleSpecs = { architecture: '', threads: 1, memory: SOME, disks: sampleDisks };
// Most computers have more than ten programs, and ten are listed.
const programsGhost = () => ghost('programs', ASKING, h('div', { class: 'lines facets' }, h('h3', { class: 'medium' }, 'Largest programs'),
  Array.from({ length: 10 }, (_, index) => h('div', { key: index, class: 'line facet' }, '\u00a0'))));
const sampleLimits = { disk: 100, disk_bytes: 50 * SOME, memory: 50, heat: true };
