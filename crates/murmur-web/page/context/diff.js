// What differs between two texts, line by line, as in the window's `kit/diff.rs`.

// Lines that did not change and are far from a change are only counted.
const NEAR_CHANGE = 1;

// The last few, since each draw asks for them again.
const knownDiffs = [];
function lineDiff(before, after) {
  const known = knownDiffs.find((one) => one.before === before && one.after === after);
  if (known) return known.lines;
  const lines = compareLines(before, after);
  knownDiffs.unshift({ before, after, lines });
  knownDiffs.length = Math.min(knownDiffs.length, 4);
  return lines;
}

// Gives [how, line]: ' ' stays, '-' goes, '+' is new.
function compareLines(before, after) {
  const [old, next] = [before, after].map((text) => (text ? clean(text).split('\n') : []));
  // The longest run of lines that both have, from each place to the end.
  const common = Array.from({ length: old.length + 1 }, () => new Uint16Array(next.length + 1));
  for (let i = old.length - 1; i >= 0; i -= 1) {
    for (let j = next.length - 1; j >= 0; j -= 1) {
      common[i][j] = old[i] === next[j] ? common[i + 1][j + 1] + 1 : Math.max(common[i + 1][j], common[i][j + 1]);
    }
  }
  const lines = [];
  let [i, j] = [0, 0];
  while (i < old.length || j < next.length) {
    if (i < old.length && j < next.length && old[i] === next[j]) {
      lines.push([' ', old[i]]);
      i += 1;
      j += 1;
    } else if (i < old.length && (j === next.length || common[i + 1][j] >= common[i][j + 1])) {
      lines.push(['-', old[i]]);
      i += 1;
    } else {
      lines.push(['+', next[j]]);
      j += 1;
    }
  }
  return lines;
}

// The same with runs of equal lines folded into ['=', how many].
function foldedDiff(before, after) {
  const lines = lineDiff(before, after);
  const isNear = lines.map((_, index) => lines.slice(Math.max(0, index - NEAR_CHANGE), index + NEAR_CHANGE + 1).some(([how]) => how !== ' '));
  const folded = [];
  lines.forEach((one, index) => {
    const last = folded.at(-1);
    if (isNear[index]) folded.push(one);
    else if (last && last[0] === '=') last[1] += 1;
    else folded.push(['=', 1]);
  });
  // One line takes no more room than its count.
  let at = 0;
  return folded.map((one) => {
    const shown = one[0] === '=' && one[1] === 1 ? lines[at] : one;
    at += one[0] === '=' ? one[1] : 1;
    return shown;
  });
}

const DIFF_WORDS = { '-': 'Goes: ', '+': 'New: ', ' ': '', '=': '' };

function diffView(before, after, name) {
  const lines = foldedDiff(before, after);
  if (!lines.some(([how]) => how === '-' || how === '+')) return note('Both texts are the same.');
  const count = (which) => lineDiff(before, after).filter(([how]) => how === which).length;
  return h('div', { key: `diff ${name}`, class: 'lines' },
    h('p', { class: 'small soft' }, [count('+') && plural(count('+'), 'new line', 'new lines'), count('-') && plural(count('-'), 'line goes', 'lines go')].filter(Boolean).join(', ')),
    diffLines(lines, name));
}

const diffLines = (lines, name) => h('div', { class: 'diff', role: 'group', 'aria-label': name }, lines.map(([how, text]) => (how === '='
      ? h('p', { class: 'small faint' }, `${text} lines stay the same`)
      : h('p', { class: { '-': 'gone', '+': 'new' }[how] || '' }, h('span', { class: 'sign', 'aria-hidden': 'true' }, how), h('span', { class: 'hidden' }, DIFF_WORDS[how]), h('span', { class: 'grow' }, text || ' ')))));
