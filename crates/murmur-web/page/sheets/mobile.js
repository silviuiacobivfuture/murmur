// The web page and the devices that are signed in there, as part of the settings.

const lastVisit = ([visit]) => (visit
  ? `Last opened from ${visit.address}, ${span(visit.at)} ago.`
  : 'No other device has opened it yet.');

function aboutDevice(devices, phone) {
  const { since, through, used } = (devices || []).find((one) => one.name === phone) || {};
  return [
    phone === state.phone && 'This device',
    since && `Signed in ${when(since)}${through ? ` on ${through}` : ''}`,
    used && phone !== state.phone && `Used ${when(used)}`,
  ].filter(Boolean).join(' · ');
}

function mobileSettings(status) {
  const { web, phones, devices, visits } = status;
  const on = Boolean(web);
  if (on) renewReach(status);
  const reached = on ? reachView(status) : [];
  const changing = isPending((action) => action.kind === 'page') ? 'Already changing' : null;
  const others = phones.filter((phone) => phone !== state.phone);
  return [
    block({ key: 'mobile' },
      line(grow(on ? badge('CHECK_CIRCLE', 'On', 'good') : badge('CIRCLE_DASHED', 'Off', 'plain'),
        word(on ? oneLine(web, 200) : 'Nothing is reachable from a phone')),
      button(on ? 'Turn off' : 'Turn on', () => (on ? openOverlay(turnOff()) : act(setPage(true))), { blocked: blocked() || changing })),
      reached.length ? reached : on && note(lastVisit(visits || [])),
      line(button('Open the page on a phone', openOnPhone, { icon: 'QR_CODE', blocked: blocked() || (on ? null : 'Turn on the web page first') }))),
    block({ key: 'devices' },
      h('div', { class: 'line wraps' }, grow(word('Signed-in devices', 'medium'), !phones.length && faint('None')),
        others.length > 0 && button('End all others', () => openOverlay(endAll()), { icon: 'X', blocked: blocked() })),
      phones.map((phone) => h('div', { key: phone, class: 'line' }, icon('DEVICE_MOBILE', 18),
        grow(word(phone), faint(aboutDevice(devices, phone))),
        button('End', () => openOverlay(endDevice(phone)), { icon: 'X', blocked: blocked(), 'aria-label': `End ${phone}` }))),
      note('A device that is signed in gets into the page of all your machines. It signs out by itself after 30 days without use.')),
    latePart(ownScript, 'servingPart'),
  ];
}

const setPage = (on) => ({ kind: 'page', on, path: 'page', body: { enabled: on } });

// The window does not ask, but this page could not undo it.
const turnOff = () => askFirst('Turn off the web page?',
  'The page then stops working on every device and on all your machines, also here. Turn it on again in the murmur window or with `murmur web enable`. Devices stay signed in.',
  'Turn off', setPage(false));

const endDevice = (phone) => askFirst(phone === state.phone ? 'End this device?' : `End the device ${phone}?`,
  phone === state.phone
    ? 'It is the one you are using now. It loses access at once. To use it again, sign in with the password.'
    : 'It loses access at once, on all your machines. To use it again, sign in there with the password.',
  'End device', { kind: 'revoke', phone, path: 'revoke', body: { phone } });

const endAll = () => askFirst('End all other devices?',
  'Each of them loses access at once, on all your machines. This device stays signed in. Somebody who knows the password can sign in again, so change it if it is not secret any more.',
  'End all others', { kind: 'web', path: 'web', body: { ask: 'end_all' }, failed: 'The other devices are still signed in', done: 'All other devices are signed out' });
