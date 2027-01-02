// Shows the address of the page, for another device. It is no secret: whoever opens it
// has to sign in.

function openOnPhone() {
  const overlay = { kind: 'address', known: state.status.phones, url: null, code: null, failure: null };
  openOverlay(overlay);
  if (state.status.web) readAddress(overlay);
}

async function readAddress(overlay) {
  overlay.failure = null;
  try {
    Object.assign(overlay, await call('address', undefined, 25000, ''));
  } catch (failure) {
    overlay.failure = failure;
  }
  draw();
}

const addressView = (overlay) => [overlayTitle('Open the page on a phone'), addressBody(overlay)];

function addressBody(overlay) {
  const { known, url, code, failure } = overlay;
  // Once the page is on, this sheet shows the address.
  if (!state.status.web) {
    return [note('The web page is off. Turn it on to use murmur on your phone. Only devices in your tailnet can open it, and each has to sign in with the password.'),
      line(button('Turn on and show', () => act({ ...setPage(true), after: () => readAddress(overlay) }), { icon: 'QR_CODE', look: 'primary', blocked: blocked() || (isPending((action) => action.kind === 'page') ? 'The page starts now' : null) }))];
  }
  if (failure) return [failureLines(failure), line(button('Try again', () => readAddress(overlay)))];
  if (!url) return note('Reading the address');
  const fresh = state.status.phones.filter((phone) => !known.includes(phone));
  return [
    note("Scan this with the phone's camera. The phone must be in the same tailnet. Then type the password of murmur there."),
    // Above the picture, and before the phone tries: one outside the tailnet shows only
    // a blank page.
    !fresh.length && reachView(state.status),
    h('div', { class: 'address-code' },
      code && codePicture(code),
      h('p', { class: 'small address' }, url),
      button('Copy address', () => copyText(url, 'Copied the address'), { icon: 'COPY', small: true })),
    fresh.length > 0 && h('div', { key: 'fresh', class: 'line', role: 'status' }, icon('CHECK_CIRCLE', 18, 'good'), word(`${fresh.join(', ')} signed in`, 'medium')),
  ];
}

// Always dark on white, because scanners expect it, with the empty border that
// they need.
function codePicture(lines) {
  const border = 4;
  const side = lines.length + 2 * border;
  const squares = lines.flatMap((text, y) =>
    [...text.matchAll(/1+/g)].map(({ 0: dark, index: x }) =>
      `M${x + border} ${y + border}h${dark.length}v1h-${dark.length}z`));
  return svg('svg', { class: 'code', viewBox: `0 0 ${side} ${side}`, role: 'img', 'aria-label': 'Picture of the address', 'shape-rendering': 'crispEdges' },
    svg('path', { d: squares.join('') }));
}
