// Shown until this device is paired.

const welcome = { code: null, name: guessName(), link: '', failure: null, busy: false };

// `murmur ui` also gives the name that it recognises this browser by.
const LINK = /#pair=([0-9a-f]{32,})(?:&name=([a-z0-9-]{1,63}))?$/;
const partsOf = (text) => LINK.exec(text.trim()) || [];
const codeIn = (text) => partsOf(text)[1] || null;

// Takes the code out of the address at once, so it does not stay in the
// browser's history.
function takeCode() {
  const [, code, name] = partsOf(location.hash);
  if (!code) return;
  if (name) welcome.name = name;
  Object.assign(welcome, { code, failure: null });
  history.replaceState(null, '', '/');
}

function guessName() {
  const known = [[/iPhone/, 'iphone'], [/iPad/, 'ipad'], [/Pixel/, 'pixel'], [/Android/, 'android'],
    [/Mac/, 'mac'], [/Windows/, 'windows'], [/Linux/, 'linux']];
  return (known.find(([pattern]) => pattern.test(navigator.userAgent)) || [null, 'phone'])[1];
}

async function pairThis() {
  const { code } = welcome;
  if (welcome.busy || !code) return;
  Object.assign(welcome, { busy: true, failure: null });
  draw();
  try {
    const { name } = await call('pair', { code, name: toLabel(welcome.name) || guessName() });
    welcome.code = null;
    state.phase = 'loading';
    addDone(`Paired as ${name}`);
    await reconnect();
  } catch (failure) {
    welcome.failure = failure;
    // Without a connection the code is unused, so trying again can work.
    if (failure !== OFFLINE) {
      welcome.code = null;
      // Finds out whether this device was already paired.
      state.phase = 'loading';
      await reconnect();
    }
  }
  welcome.busy = false;
  draw();
}

function useLink() {
  welcome.code = codeIn(welcome.link);
  welcome.failure = welcome.code ? null : {
    message: 'this is not a pairing link',
    why: 'a pairing link contains #pair= and a long code',
    fix: 'copy the whole link that murmur shows on the computer',
  };
  draw();
}

function welcomeView() {
  const { failure } = welcome;
  const enter = (then) => (event) => { if (event.key === 'Enter' && !event.isComposing) then(); };
  const wrong = failure && h('div', { key: 'failure', role: 'alert' }, failureLines(failure));
  if (welcome.code) {
    return h('div', { key: 'pair', class: 'welcome' }, block(null,
      icon('DEVICE_MOBILE', 36), h('h1', { class: 'title' }, 'Pair this device?'),
      note('It can then see what your agents do, answer approvals, write to them and change the settings. It also finds your other machines by itself if this one is off. You can remove it again on the computer at any time.'),
      field('device-name', 'Name for this device', welcome.name, (value) => { welcome.name = value; }, {
        maxlength: 63, onkeydown: enter(pairThis),
      }),
      wrong,
      button(welcome.busy ? 'Pairing' : 'Pair this device', pairThis, { look: 'primary', blocked: welcome.busy && 'It is being paired' })));
  }
  return h('div', { key: 'unpaired', class: 'welcome' }, block(null,
    icon('QR_CODE', 36), h('h1', { class: 'title' }, 'This device is not paired'),
    note('On any of your computers, open murmur and choose Pair a phone under Settings, or run `murmur web pair`. Then scan the code with this device\u2019s camera. Each code works once, for 5 minutes.'),
    wrong,
    field('pair-link', 'Or paste the pairing link', welcome.link, (value) => { welcome.link = value; }, {
      inputmode: 'url', onkeydown: enter(useLink),
    }),
    button('Use this link', useLink)));
}
