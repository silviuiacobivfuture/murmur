// Shows the code that pairs another phone.

function pairPhone() {
  openOverlay({ kind: 'pair', known: state.status.phones, seen: visitors(), waiting: true, failure: null, url: null });
  askForCode();
}

const askForCode = () => act({ kind: 'pair', path: 'pairing', body: {} });

function renewCode(overlay) {
  Object.assign(overlay, { waiting: true, failure: null, url: null });
  askForCode();
}

const codeSeconds = (overlay) => Math.ceil(Math.max(0, overlay.expires - now()) / 1000);

function pairView(overlay) {
  return [overlayTitle('Pair a phone'), pairBody(overlay)];
}

function pairBody(overlay) {
  if (overlay.waiting) return note('Creating a code');
  if (overlay.failure) {
    return [failureLines(overlay.failure), line(button('Try again', () => renewCode(overlay)))];
  }
  const seconds = codeSeconds(overlay);
  if (!seconds) {
    return [
      icon('HOURGLASS', 20, 'warn'),
      note('This code has expired. Codes work once and only for a short time.'),
      line(button('New code', () => renewCode(overlay), { icon: 'QR_CODE', look: 'primary' })),
    ];
  }
  return [
    note("Scan this with the phone's camera. The phone must be in the same tailnet."),
    // Above the code, and before the phone tries: one outside the tailnet shows only a
    // blank page.
    !hasArrived(overlay) && reachView(state.status),
    h('div', { class: 'pairing-code' },
      overlay.code && codePicture(overlay.code),
      h('p', { class: 'medium' }, `Valid for ${Math.floor(seconds / 60)}:${two(seconds % 60)}`),
      h('p', { class: 'small address' }, overlay.url),
      button('Copy address', () => copyText(overlay.url, 'Copied the address'), { icon: 'COPY', small: true })),
    hasArrived(overlay) && note('A device opened the page. Confirm on it to pair it.'),
  ];
}

const visitors = () => (state.status.visits || []).map(({ address }) => address);

// Only addresses that are new count, since this device visits the page as well.
const hasArrived = ({ seen }) => visitors().some((address) => !seen.includes(address));

// Always dark on white, because scanners expect it, with the empty border that
// they need.
function codePicture(lines) {
  const border = 4;
  const side = lines.length + 2 * border;
  const squares = lines.flatMap((text, y) =>
    [...text.matchAll(/1+/g)].map(({ 0: dark, index: x }) =>
      `M${x + border} ${y + border}h${dark.length}v1h-${dark.length}z`));
  return svg('svg', { class: 'code', viewBox: `0 0 ${side} ${side}`, role: 'img', 'aria-label': 'Pairing code', 'shape-rendering': 'crispEdges' },
    svg('path', { d: squares.join('') }));
}

// The countdown changes every second while it can be seen.
setInterval(() => { if (state.overlay && state.overlay.kind === 'pair' && state.overlay.url) draw(); }, 1000);
