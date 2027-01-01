// Draws the marks of the Human on a picture. All places are those of the picture as it
// came, so it can be turned and cut at any time.
//
// A value is { turn, crop, marks }: quarter turns to the right, the part that stays, and
// { tool, colour, size, points, text, turn } for each mark.

const COLOURS = [['Red', '#e0322f'], ['Yellow', '#f2b705'], ['Green', '#1f9d55'], ['Blue', '#2b6ef2'], ['Black', '#16181d']];
const TOOLS = [['pen', null, 'Pen'], ['arrow', null, 'Arrow'], ['box', null, 'Box'], ['text', null, 'Text'], ['crop', null, 'Crop']];

const areaOf = (base, { crop }) => crop || { x: 0, y: 0, width: base.width, height: base.height };
const sizeOf = (area, turn) => (turn % 2 ? [area.height, area.width] : [area.width, area.height]);

// From the picture to the canvas, as `setTransform` takes it.
function wayOf({ x, y, width, height }, turn, by) {
  return [
    [by, 0, 0, by, -x * by, -y * by],
    [0, by, -by, 0, (y + height) * by, -x * by],
    [-by, 0, 0, -by, (x + width) * by, (y + height) * by],
    [0, -by, by, 0, -y * by, (x + width) * by],
  ][turn];
}
// And back.
function backFrom([a, b, c, d, e, f], x, y) {
  const by = a * a + b * b;
  return [(a * (x - e) + b * (y - f)) / by, (c * (x - e) + d * (y - f)) / by];
}

const between = ([[x, y], ...more]) => {
  const [left, top] = more[more.length - 1] || [x, y];
  return { x: Math.min(x, left), y: Math.min(y, top), width: Math.abs(left - x), height: Math.abs(top - y) };
};

function drawMark(context, { tool, colour, size, points, text, turn }) {
  Object.assign(context, { strokeStyle: colour, fillStyle: colour, lineWidth: size, lineCap: 'round', lineJoin: 'round' });
  const [[x, y]] = points;
  const [left, top] = points.at(-1);
  context.beginPath();
  if (tool === 'pen') {
    context.moveTo(x, y);
    for (const [across, down] of points) context.lineTo(across, down);
    context.stroke();
  } else if (tool === 'box') {
    const box = between(points);
    context.strokeRect(box.x, box.y, box.width, box.height);
  } else if (tool === 'arrow') {
    const far = Math.hypot(left - x, top - y);
    const head = Math.min(size * 5, far);
    const angle = Math.atan2(top - y, left - x);
    context.moveTo(x, y);
    context.lineTo(left - Math.cos(angle) * head * 0.8, top - Math.sin(angle) * head * 0.8);
    context.stroke();
    context.beginPath();
    context.moveTo(left, top);
    for (const side of [-0.45, 0.45]) context.lineTo(left - Math.cos(angle + side) * head, top - Math.sin(angle + side) * head);
    context.closePath();
    context.fill();
  } else if (tool === 'text') {
    context.save();
    context.translate(x, y);
    context.rotate((-turn * Math.PI) / 2);
    context.font = `600 ${size * 7}px Sans, system-ui, sans-serif`;
    context.textBaseline = 'middle';
    // A light line around it, so that it can be read on everything.
    Object.assign(context, { strokeStyle: '#ffffff', lineWidth: size * 1.4 });
    context.strokeText(text, 0, 0);
    context.fillText(text, 0, 0);
    context.restore();
  }
}

// Draws it all, with the longer side at most `longest`. Returns the way to the canvas.
function drawAll(canvas, base, value, live = null, longest = Infinity) {
  const area = areaOf(base, value);
  const [width, height] = sizeOf(area, value.turn);
  const by = Math.min(longest / Math.max(width, height), 1);
  const [across, down] = [Math.max(Math.round(width * by), 1), Math.max(Math.round(height * by), 1)];
  if (canvas.width !== across || canvas.height !== down) Object.assign(canvas, { width: across, height: down });
  const context = canvas.getContext('2d');
  const way = wayOf(area, value.turn, by);
  context.setTransform(1, 0, 0, 1, 0, 0);
  context.clearRect(0, 0, across, down);
  context.setTransform(...way);
  context.drawImage(base, 0, 0);
  for (const mark of value.marks) drawMark(context, mark);
  if (live && live.tool !== 'crop') drawMark(context, live);
  if (live && live.tool === 'crop') {
    const part = between(live.points);
    context.fillStyle = 'rgb(0 0 0 / 55%)';
    context.beginPath();
    context.rect(area.x, area.y, area.width, area.height);
    context.rect(part.x, part.y, part.width, part.height);
    context.fill('evenodd');
    Object.assign(context, { strokeStyle: '#ffffff', lineWidth: 2 / by });
    context.strokeRect(part.x, part.y, part.width, part.height);
  }
  return way;
}

// The part of a crop that is in the picture, or nothing if it is too small to be meant.
function cropOf(points, area) {
  const { x, y, width, height } = between(points);
  const [left, top] = [Math.max(Math.round(x), area.x), Math.max(Math.round(y), area.y)];
  const made = { x: left, y: top, width: Math.min(Math.round(x + width), area.x + area.width) - left, height: Math.min(Math.round(y + height), area.y + area.height) - top };
  return made.width >= 8 && made.height >= 8 ? made : null;
}
