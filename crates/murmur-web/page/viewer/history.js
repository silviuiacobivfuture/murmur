// What was changed, step by step. Each step is a whole value, which shares with the one
// before what stayed the same.

const MOST_STEPS = 300;

function stepsOf(first, most = MOST_STEPS) {
  let now = first;
  const before = [];
  const after = [];
  const go = (from, to) => {
    if (!from.length) return false;
    to.push(now);
    now = from.pop();
    return true;
  };
  return {
    now: () => now,
    // With `joins` it belongs to the last step, as the letters of a word do.
    set(value, joins = false) {
      if (!joins || !before.length) before.push(now);
      if (before.length > most) before.shift();
      after.length = 0;
      now = value;
    },
    undo: () => go(before, after),
    redo: () => go(after, before),
    canUndo: () => before.length > 0,
    isChanged: () => now !== first,
  };
}
