// The web page and its phones, as part of the settings.

// Tells a phone that cannot connect from one that is not paired.
const lastVisit = ([visit]) => (visit
  ? `Last opened from ${visit.address}, ${span(visit.at)} ago.`
  : 'No other device has opened it yet.');

// Shows a device that somebody let in without the Human.
function pairedSince(devices, phone) {
  const device = (devices || []).find((one) => one.name === phone);
  return device && `Paired ${when(device.since)}${device.through ? ` through ${device.through}` : ''}`;
}

function mobileSettings(status) {
  const { web, phones, devices, visits } = status;
  const on = Boolean(web);
  if (on) renewReach(status);
  const reached = on ? reachView(status) : [];
  const changing = isPending((action) => action.kind === 'page') ? 'Already changing' : null;
  return block({ key: 'mobile' },
    line(grow(on ? badge('CHECK_CIRCLE', 'On', 'good') : badge('CIRCLE_DASHED', 'Off', 'plain'),
      word(on ? oneLine(web, 200) : 'Nothing is reachable from a phone')),
    button(on ? 'Turn off' : 'Turn on', () => (on ? openOverlay(turnOff()) : act(setPage(true))), { blocked: blocked() || changing })),
    reached.length ? reached : on && note(lastVisit(visits || [])),
    h('div', { class: 'line wraps' }, grow(word('Paired devices', 'medium'),
      !phones.length && faint('None. To pair one, scan a code once')),
    button('Pair a phone', pairPhone, {
      icon: 'QR_CODE', blocked: blocked() || (on ? null : 'Turn on the web page first'),
    })),
    phones.map((phone) => h('div', { key: phone, class: 'line' }, icon('DEVICE_MOBILE', 18),
      grow(word(phone), faint([phone === state.phone && 'This device', pairedSince(devices, phone)].filter(Boolean).join(' · '))),
      button('Remove', () => openOverlay(revokePhone(phone)), {
        icon: 'TRASH', blocked: blocked(), 'aria-label': `Remove ${phone}`,
      }))),
    on && addressLines());
}

const setPage = (on) => ({ kind: 'page', on, path: 'page', body: { enabled: on } });

// The window does not ask, but this page could not undo it.
const turnOff = () => askFirst('Turn off the web page?',
  'This page then stops working on every device, also here. Turn it on again in the murmur window or with `murmur web enable`. Paired devices stay paired.',
  'Turn off', setPage(false));

const revokePhone = (phone) => askFirst(phone === state.phone ? 'Remove this device?' : `Remove the device ${phone}?`,
  phone === state.phone
    ? 'It is the one you are using now. It loses access at once. To use it again, pair it again.'
    : 'It loses access at once. To use it again, pair it again.',
  'Remove device', { kind: 'revoke', phone, path: 'revoke', body: { phone } });
