// The panes of a tab, as a tree. A node is a pane { id, machine, agent, name }
// or a split { id, split, ratio, kids } whose two kids are beside each other
// (`right`) or one above the other (`down`).

const LEAST = 0.1;
const STEP_SIZE = 0.05;
const MOST_PANES = 12;

let lastNode = 0;
const nodeId = () => {
  lastNode += 1;
  return `p${lastNode}`;
};
const inBounds = (ratio) => Math.min(Math.max(Number(ratio) || 0.5, LEAST), 1 - LEAST);
const newPane = (machine = null, agent = null, name = '') => ({ id: nodeId(), machine, agent, name });
const isSplitNode = (node) => Boolean(node.kids);

const panesOf = (node) => (isSplitNode(node) ? node.kids.flatMap(panesOf) : [node]);
const paneIn = (root, id) => panesOf(root).find((pane) => pane.id === id);

// The same tree with something else in place of one node, or without it.
function replaced(node, id, put) {
  if (node.id === id) return put;
  if (!isSplitNode(node)) return node;
  const kids = node.kids.map((kid) => replaced(kid, id, put)).filter(Boolean);
  return kids.length === 2 ? { ...node, kids } : kids[0];
}

const splitAt = (root, id, split, fresh) =>
  replaced(root, id, { id: nodeId(), split, ratio: 0.5, kids: [paneIn(root, id), fresh] });

function swapped(node, a, b) {
  if (isSplitNode(node)) return { ...node, kids: node.kids.map((kid) => swapped(kid, a, b)) };
  if (node.id === a.id) return b;
  return node.id === b.id ? a : node;
}

// Where everything is, in parts of the whole: the panes, and the borders that
// can be moved, each with the area that it divides.
function placesOf(root) {
  const panes = new Map();
  const borders = [];
  const walk = (node, box) => {
    if (!isSplitNode(node)) {
      panes.set(node.id, box);
      return;
    }
    const { x, y, w, h: high } = box;
    const { ratio, kids: [first, second] } = node;
    if (node.split === 'right') {
      walk(first, { ...box, w: w * ratio });
      walk(second, { ...box, x: x + w * ratio, w: w * (1 - ratio) });
    } else {
      walk(first, { ...box, h: high * ratio });
      walk(second, { ...box, y: y + high * ratio, h: high * (1 - ratio) });
    }
    borders.push({ node, box });
  };
  walk(root, { x: 0, y: 0, w: 1, h: 1 });
  return { panes, borders };
}

// The pane beside another one: the nearest, then the one with most in common.
function neighbour(root, id, way) {
  const { panes } = placesOf(root);
  const from = panes.get(id);
  const isAcross = way === 'left' || way === 'right';
  const near = 1e-6;
  const found = [];
  for (const [other, box] of panes) {
    if (other === id) continue;
    const distance = {
      left: from.x - (box.x + box.w), right: box.x - (from.x + from.w),
      up: from.y - (box.y + box.h), down: box.y - (from.y + from.h),
    }[way];
    const shared = isAcross
      ? Math.min(from.y + from.h, box.y + box.h) - Math.max(from.y, box.y)
      : Math.min(from.x + from.w, box.x + box.w) - Math.max(from.x, box.x);
    if (distance > -near && shared > near) found.push({ other, distance, shared });
  }
  found.sort((a, b) => (Math.abs(a.distance - b.distance) > near ? a.distance - b.distance : b.shared - a.shared));
  return found.length ? found[0].other : null;
}

// Moves the nearest border on that side of a pane, or else the one opposite.
function resized(root, id, way) {
  const wanted = way === 'left' || way === 'right' ? 'right' : 'down';
  const by = way === 'left' || way === 'up' ? -STEP_SIZE : STEP_SIZE;
  const above = [];
  const walk = (node) => {
    if (!isSplitNode(node)) return node.id === id;
    const place = node.kids.findIndex(walk);
    if (place >= 0 && node.split === wanted) above.push({ node, place });
    return place >= 0;
  };
  walk(root);
  const found = above.find(({ place }) => place === (by > 0 ? 0 : 1)) || above[0];
  if (!found) return root;
  return replaced(root, found.node.id, { ...found.node, ratio: inBounds(found.node.ratio + by) });
}
