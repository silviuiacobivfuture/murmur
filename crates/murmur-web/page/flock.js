// The picture at the top: every machine is a wire and every agent a bird on it.
// Working agents fly, idle ones sit, and a broken wire is an unreachable
// machine. The words below it say the same, so screen readers skip it.

const PERCHED = 'M-6-3C-4-10 1-12 4-11 6-13 9-12 9-10l2.4 1.2L8.7-8.2C8-4 4-1 0-1L-9 3z';
const FLYING = 'M-10-5C-6-9-1-7 0-2 1-7 6-9 10-5 5-6 2-3 0 3-2-3-5-6-10-5z';
const TALL = 84;
const WIRE = 62;

function flock(status, width) {
  const machines = status.machines;
  if (!machines.length) return null;
  const waiting = new Set(unanswered(status).map((item) => `${hex(item.event.message.machine)} ${item.event.message.to.agent}`));
  const weights = machines.map((machine) => Math.min(machine.agents.length, 12) + 1.4);
  const total = weights.reduce((sum, weight) => sum + weight, 0);
  const parts = [pole(1)];
  let left = 1;
  machines.forEach((machine, index) => {
    const long = ((width - 2) * weights[index]) / total;
    parts.push(wire(machine, left, long, waiting));
    left += long;
    parts.push(pole(left));
  });
  return svg('svg', {
    class: 'flock', viewBox: `0 0 ${width} ${TALL}`, height: TALL, 'aria-hidden': 'true', key: 'flock',
  }, parts);
}

const pole = (x) => svg('path', { class: 'pole', d: `M${x.toFixed(1)} ${WIRE - 8}V${TALL}` });

function wire(machine, left, long, waiting) {
  const sag = Math.min(12, long / 12);
  const right = left + long;
  const line = `M${left.toFixed(1)} ${WIRE}Q${(left + long / 2).toFixed(1)} ${WIRE + sag * 2} ${right.toFixed(1)} ${WIRE}`;
  const birds = machine.agents.slice(0, 12);
  const step = long / (birds.length + 1);
  const scale = Math.min(1.25, Math.max(0.55, step / 21));
  return svg('g', { class: machine.online ? 'wire' : 'wire down' },
    svg('path', { class: 'line', d: line }),
    birds.map((agent, index) => {
      const part = (index + 1) / (birds.length + 1);
      const x = left + long * part;
      const y = WIRE + 4 * sag * part * (1 - part);
      const [kind] = condition(machine, agent);
      const flies = kind === 'working';
      // Varied by name, so that a bird keeps its place between updates.
      const mood = [...agent.name].reduce((sum, letter) => sum + letter.charCodeAt(0), 0);
      const lift = flies ? 26 + (mood % 3) * 9 : 0;
      const turn = mood % 2 ? 1 : -1;
      const called = waiting.has(`${hex(machine.id)} ${agent.name}`) ? ' called' : '';
      return svg('g', { transform: `translate(${x.toFixed(1)} ${(y - lift).toFixed(1)}) scale(${(scale * turn).toFixed(2)} ${scale.toFixed(2)})` },
        svg('path', { class: `bird ${kind}${called} beat${mood % 3}`, d: flies ? FLYING : PERCHED }));
    }));
}
