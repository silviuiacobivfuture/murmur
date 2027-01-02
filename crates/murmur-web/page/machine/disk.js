// What fills a disk of a machine: the scan, a picture of the largest parts, and the
// list of them, level by level. It shows and never deletes.

// Its style and the numbers of the machine came with the rest of the page of a machine.
const { askMachine, gaugesOf, gauges, fullShare, sumOf, ASKING, sampleLive, percent } = machinesScript.made;

const filesIn = (count) => `${count.toLocaleString('en')} ${count === 1 ? 'file' : 'files'}`;
const KINDS = {
  builds: 'Build outputs', libraries: 'Loaded libraries', caches: 'Caches', containers: 'Containers', downloads: 'Downloads', trash: 'Trash', logs: 'Logs', murmur: 'murmur', system: 'System and programs',
};
// The largest parts, each with a tone of its own. One hue, and a darker tone is less.
const TONES = 8;
const LISTED = 30;

const diskPolls = new Set();

async function askDisk(id, topic) {
  const known = gaugesOf(id);
  const isWanted = () => gauges.known.get(id) === known;
  known.diskBusy = true;
  try {
    const scan = await askMachine(id, { disk: topic });
    if (!isWanted()) return;
    // What only tells that a scan runs has no result with it.
    known.disk = scan.found || !known.disk ? scan : { ...scan, found: known.disk.found };
    known.diskFailure = null;
  } catch (failure) {
    if (!isWanted()) return;
    if (failure.code === LOCKED) state.unlocked = false;
    known.diskFailure = failure;
  }
  known.diskBusy = false;
  draw();
  if (known.diskNext) {
    const next = known.diskNext;
    known.diskNext = null;
    showDisk(id, ...next);
  }
}

function showDisk(id, place = null, under = []) {
  const known = gaugesOf(id);
  // It comes as soon as the answer on its way is there.
  if (known.diskBusy) {
    known.diskNext = [place, under];
    return;
  }
  const before = known.under;
  known.under = under;
  askDisk(id, { show: { place, under, levels: 2 } }).then(() => {
    if (known.diskFailure && known.diskFailure.code === 'disk.no_result') Object.assign(known, { under: before });
  });
}

// Asks how far it is, while somebody looks.
async function followScan(id) {
  if (diskPolls.has(id)) return;
  diskPolls.add(id);
  await pause(1500);
  diskPolls.delete(id);
  const known = gauges.known.get(id);
  if (!known || state.view !== 'Machine' || state.machine !== id || document.hidden || known.diskBusy) {
    draw();
    return;
  }
  await askDisk(id, { show: { place: null, under: [], levels: 2 } });
  if (known.disk && !known.disk.running) say('The scan is done');
}

const startScan = (id, place) => {
  gaugesOf(id).under = [];
  return askDisk(id, { scan: { place } });
};

function scanLine(id, running) {
  const { place, files, size: found, of } = running;
  const amount = `${files.toLocaleString('en')} files, ${size(found)}${of ? ` of ${size(of)}` : ''} so far`;
  return h('div', { key: 'running', class: 'lines scan' },
    h('div', { class: 'line wraps' }, h('p', { class: 'grow', role: 'status' }, h('span', { class: 'medium' }, `Scanning ${oneLine(place, 60)}`), h('br'), h('span', { class: 'small soft' }, amount)),
      button('Stop', () => askDisk(id, 'stop'), { id: 'scan-stop', icon: 'X', blocked: blocked() })),
    of ? progress(found / of, `Scanning ${place}`) : null,
    note('It reads names and sizes, and never what is in a file. It steps back when the machine is busy.'));
}

// Fills a field with blocks as large as their shares, near to squares: a row takes
// more as long as that makes its worst block better.
function layOut(sizes, box) {
  const all = sizes.reduce((sum, one) => sum + one, 0);
  const scale = (box.w * box.h) / (all || 1);
  const places = [];
  let { x, y, w, h: height } = box;
  let rest = sizes.map((one) => one * scale);
  while (rest.length) {
    const side = Math.max(Math.min(w, height), 0.001);
    const worst = (row) => {
      const sum = row.reduce((total, one) => total + one, 0);
      return Math.max((side * side * row[0]) / (sum * sum), (sum * sum) / (side * side * row.at(-1)));
    };
    let count = 1;
    while (count < rest.length && worst(rest.slice(0, count + 1)) <= worst(rest.slice(0, count))) count += 1;
    const row = rest.slice(0, count);
    const thick = row.reduce((sum, one) => sum + one, 0) / side;
    let at = 0;
    for (const one of row) {
      const long = one / thick;
      places.push(w >= height ? { x, y: y + at, w: thick, h: long } : { x: x + at, y, w: long, h: thick });
      at += long;
    }
    if (w >= height) [x, w] = [x + thick, w - thick];
    else [y, height] = [y + thick, height - thick];
    rest = rest.slice(count);
  }
  return places;
}

const BLOCKS_HIGH = 300;
const toneOf = (index) => Math.min(index, TONES - 1);

// The picture of the parts. The list below has the same and is for the keyboard and
// screen readers.
function blocksOf(parts, all, open) {
  const wide = Math.min(viewWidth() - (isNarrow() ? 0 : 288), 860);
  const shown = parts.filter((part) => part.size > all / 400).slice(0, 40);
  const small = all - sumOf(shown, (part) => part.size);
  const sizes = [...shown.map((part) => part.size), ...(small > all / 400 ? [small] : [])];
  const places = layOut(sizes, { x: 0, y: 0, w: wide, h: BLOCKS_HIGH });
  const css = ({ x, y, w, h: height }) => ({ left: `${((100 * x) / wide).toFixed(3)}%`, top: `${y.toFixed(1)}px`, width: `${((100 * w) / wide).toFixed(3)}%`, height: `${height.toFixed(1)}px` });
  return h('div', { key: 'blocks', class: 'blocks', 'aria-hidden': 'true', css: { height: `${BLOCKS_HIGH}px` } }, places.map((place, index) => {
    const part = shown[index];
    const hasWords = place.w > 76 && place.h > 44;
    const inner = part && part.parts && place.w > 90 && place.h > 90 ? part.parts.filter(({ size: one }) => one > part.size / 60) : [];
    const lines = inner.length > 1 ? layOut([...inner.map((one) => one.size), Math.max(part.size - sumOf(inner, (one) => one.size), 1)], { x: 0, y: 0, w: 100, h: 100 }) : [];
    return h('button', {
      type: 'button', key: part ? part.name : ' rest', class: `disk-block tone-${part ? toneOf(index) : 'rest'}`, tabindex: -1, css: css(place), 'data-tip': part ? `${oneLine(part.name, 80)}, ${size(part.size)}` : `Smaller things, ${size(small)}`,
      onclick: part && canOpen(part) ? () => open(part) : null,
    }, lines.map((at) => h('span', { class: 'inside', css: { left: `${at.x}%`, top: `${at.y}%`, width: `${at.w}%`, height: `${at.h}%` } })),
    hasWords && h('span', { class: 'lines block-words' }, word(part ? oneLine(part.name, 60) : 'Smaller things', 'medium small'), word(size(sizes[index]), 'small')));
  }));
}

const canOpen = (part) => !part.is_file && !part.unreadable && (part.more || (part.parts || []).length > 0);

// "/home/ann" of the place and what is opened below it.
function wayTo(id, known, found) {
  const go = (under) => showDisk(id, found.place, under);
  const steps = [found.place, ...known.under];
  return h('nav', { key: 'way', class: 'line wraps disk-way', 'aria-label': 'Where you are on the disk' }, steps.map((name, index) => (index === steps.length - 1
    ? h('span', { class: 'medium cut', 'aria-current': 'location' }, index ? oneLine(name, 60) : `What is on ${oneLine(name, 60)}`)
    : [button(oneLine(name, 40), () => go(known.under.slice(0, index)), { id: `way-${index}`, class: 'button', blocked: blocked() }), icon('CARET_RIGHT', 14)])));
}

function partRow(id, known, found, part, index, all) {
  const open = () => showDisk(id, found.place, [...known.under, part.name]);
  const about = [part.kind && KINDS[part.kind], part.unreadable ? 'Not readable' : part.is_file ? 'File' : filesIn(part.files)].filter(Boolean).join(' · ');
  const share = all ? part.size / all : 0;
  const inside = [h('span', { class: `disk-tone tone-${toneOf(index)}`, 'aria-hidden': 'true' }),
    h('span', { class: 'lines grow' }, word(oneLine(part.name, 120), 'medium'), h('span', { class: 'small soft cut' }, about),
      h('span', { class: 'meter', 'aria-hidden': 'true' }, h('span', { css: { width: `${(share * 100).toFixed(1)}%` } }))),
    h('span', { class: 'lines ends-at' }, h('span', { class: 'medium' }, size(part.size)), h('span', { class: 'small soft' }, share < 0.01 ? 'under 1 %' : `${Math.round(share * 100)} %`))];
  if (!canOpen(part)) return h('div', { key: part.name, class: 'row bleed' }, inside, h('span', { css: { width: '12px' }, 'aria-hidden': 'true' }));
  return row({ key: part.name, height: null, bleed: true, leads: true, 'data-item': '', name: `Open ${oneLine(part.name, 120)}, ${size(part.size)}, ${about}` }, open, inside);
}

function foundParts(id, known, found) {
  const { part } = found;
  const parts = [...(part.parts || [])].sort((a, b) => b.size - a.size);
  const all = part.size;
  const open = (one) => showDisk(id, found.place, [...known.under, one.name]);
  const isRoot = !known.under.length;
  const rest = isRoot && found.used !== null && found.used !== undefined ? Math.max(0, found.used - all) : 0;
  const smaller = all - sumOf(parts, (one) => one.size);
  const listed = parts.slice(0, openedParts.has('disk all') ? parts.length : LISTED);
  const unreadable = found.unreadable > 0 && [`Not readable: ${plural(found.unreadable, 'folder', 'folders')}`, found.unreadable_places.length > 0 && `, such as ${found.unreadable_places.slice(0, 3).map((place) => oneLine(place, 60)).join(', ')}`].filter(Boolean).join('');
  return [
    wayTo(id, known, found),
    h('p', { key: 'all', class: 'line wraps' }, h('span', { class: 'strong' }, size(all)), faint(`${filesIn(part.files)}, scanned ${when(found.at)}${found.measure === 'length' ? ', by length and not by room on the disk' : ''}`)),
    !isPhone() && parts.length > 1 && blocksOf(parts, all, open),
    parts.length ? h('div', { key: 'parts', class: 'rows disk-parts' }, listed.map((one, index) => partRow(id, known, found, one, index, all))) : note('Nothing in here is large enough to be shown.'),
    parts.length > 0 && smaller > all / 1000 && h('p', { key: 'smaller', class: 'line small soft' }, h('span', { class: 'grow' }, 'Smaller things, not listed'), h('span', null, size(smaller))),
    parts.length > listed.length && line(button(`Show all ${parts.length}`, () => {
      openedParts.add('disk all');
      draw();
    }, { id: 'disk-all' })),
    rest > all / 100 && note(`${size(rest)} more is used on this disk. The scan did not find what that is: files that murmur may not read, snapshots, or what the file system needs for itself.`),
    isRoot && unreadable && note(`${unreadable}. What is in there is not counted.`),
    isRoot && groupsOf(found.groups),
  ];
}

// What can often go, by its kind. murmur only names it.
const groupsOf = (groups) => groups.length > 0 && h('div', { key: 'groups', class: 'lines disk-groups' }, h('h3', { class: 'medium' }, 'By kind'),
  [...groups].sort((a, b) => b.size - a.size).map(({ kind, size: bytes, count, largest }) => h('div', { key: kind, class: 'line top group-line' },
    h('div', { class: 'lines grow' }, h('span', { class: 'medium' }, KINDS[kind] || 'Other'), h('span', { class: 'small soft breaks' }, [plural(count, 'place', 'places'), largest.length && `largest ${oneLine(largest[0][0], 100)}`].filter(Boolean).join(', '))),
    h('span', { class: 'medium' }, size(bytes)))), note('murmur deletes nothing here. An agent on this machine can help you, if you ask it.'));

// A scan of only one folder, which is quicker than that of a disk.
function oneFolder(id, known) {
  const folder = (known.typedFolder || '').trim();
  const wrong = !folder ? 'Type a folder first' : /^([\\/]|[a-z]:[\\/])/i.test(folder) ? null : 'Begin with / or a drive, so that the folder is clear';
  return h('div', { key: 'one folder', class: 'lines' },
    checkedField('scan-typed', 'Scan only one folder', known.typedFolder || '', (value) => { known.typedFolder = value; }, { hint: '/home/ann/projects', autocapitalize: 'off' }),
    line(button('Scan this folder', () => startScan(id, folder), { id: 'scan-folder', icon: 'MAGNIFYING_GLASS', blocked: blocked() || (known.diskBusy ? 'Wait a moment' : wrong) })));
}

function diskPart(machine) {
  const id = hex(machine.id);
  const known = gaugesOf(id);
  const { disk, diskFailure, specs, live } = known;
  const disks = (live || specs || sampleLive()).disks;
  const scan = (place) => () => startScan(id, place);
  const running = disk && disk.running;
  const found = disk && disk.found;
  const bars = disks.map((one) => h('div', { key: one.place, class: 'lines disk-line' },
    h('div', { class: 'line wraps' }, h('span', { class: 'medium grow breaks' }, oneLine(one.place, 80)), h('span', { class: 'small soft' }, `${size(one.available)} free of ${size(one.total)}`),
      !(found && found.place === one.place) && !running && button('Scan', scan(one.place), { 'aria-label': `Scan ${one.place}`, blocked: blocked() || (known.diskBusy ? 'Wait a moment' : null) })),
    progress(fullShare(one) / 1000, `${one.place} is ${percent(fullShare(one))} full`)));
  return [
    h('div', { key: 'disks', class: 'block' }, live || specs ? bars : ghost('disks', ASKING, bars)),
    running && scanLine(id, running),
    diskFailure && h('div', { key: 'failed', class: 'lines', role: 'alert' }, failureLines(diskFailure), line(button('Try again', () => {
      known.diskFailure = null;
      showDisk(id);
    }, { id: 'disk-again' }))),
    found ? foundParts(id, known, found) : !running && !diskFailure && h('div', { key: 'none', class: 'block' }, note('A scan shows what fills the disk. It reads names and sizes only, and can take some minutes.'),
      line(button('Scan the disk with your files', scan(null), { id: 'scan', icon: 'MAGNIFYING_GLASS', look: 'primary', blocked: blocked() || (known.diskBusy ? 'Wait a moment' : null) }))),
    found && !running && line(button('Scan again', scan(found.place), { id: 'scan-again', icon: 'ARROWS_CLOCKWISE', blocked: blocked() })),
    !running && oneFolder(id, known),
  ];
}

diskScript.made = { diskPart, showDisk, followScan };
