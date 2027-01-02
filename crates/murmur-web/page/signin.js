// Shown until somebody signs in on this device with the password of murmur.

// `until` is when the next password is compared, after too many wrong ones.
const welcome = { name: guessName(), password: '', failure: null, busy: false, until: 0 };

// Until 0.9 a code let a device in. Its links still lead here.
const OLD_LINK = /^#pair=/;
const NO_CODES = {
  code: 'web.no_codes', message: 'a device needs no code any more',
  why: 'the page asks for the password of murmur', fix: 'type the password here',
};

function takeOldCode() {
  if (!OLD_LINK.test(location.hash)) return;
  welcome.failure = NO_CODES;
  history.replaceState(null, '', '/');
}

function guessName() {
  const known = [[/iPhone/, 'iphone'], [/iPad/, 'ipad'], [/Pixel/, 'pixel'], [/Android/, 'android'],
    [/Mac/, 'mac'], [/Windows/, 'windows'], [/Linux/, 'linux']];
  return (known.find(([pattern]) => pattern.test(navigator.userAgent)) || [null, 'phone'])[1];
}

const pauseLeft = () => Math.ceil(Math.max(0, welcome.until - Date.now()) / 1000);

async function signIn() {
  const { password } = welcome;
  if (welcome.busy || !password || pauseLeft()) return;
  Object.assign(welcome, { busy: true, failure: null });
  draw();
  try {
    const { name } = await call('signin', { password, name: toLabel(welcome.name) || guessName() }, 60000, '');
    welcome.password = '';
    state.phase = 'loading';
    addDone(`Signed in. This device is called ${name}`);
    await reconnect();
  } catch (failure) {
    welcome.failure = failure;
    // It may have moved meanwhile. What was typed stays, as without a connection.
    if (failure.code === MOVED) follow(failure);
    else if (failure !== OFFLINE) welcome.password = '';
    const [, seconds] = /\bin (\d+) seconds?\b/.exec(failure.why || '') || [];
    if (seconds) welcome.until = Date.now() + seconds * 1000;
    wantFocus('murmur-password');
  }
  welcome.busy = false;
  draw();
}

function welcomeView() {
  const { failure, busy, password } = welcome;
  const enter = (event) => { if (event.key === 'Enter' && !event.isComposing) signIn(); };
  const left = pauseLeft();
  const reason = busy ? 'The password is compared' : left ? `Wait ${plural(left, 'second', 'seconds')}` : password ? null : 'Type the password first';
  return h('div', { key: 'signin', class: 'welcome' }, block(null,
    icon('LOCK', 36), h('h1', { class: 'title' }, 'Sign in to murmur'),
    note('Type the password of murmur. It is the one that you chose when you set up your first machine.'),
    field('murmur-password', 'Password of murmur', password, (value) => { welcome.password = value; }, {
      type: 'password', autocomplete: 'current-password', onkeydown: enter,
    }),
    field('device-name', 'Name for this device', welcome.name, (value) => { welcome.name = value; }, { maxlength: 63, onkeydown: enter }),
    failure && h('div', { key: 'failure', role: 'alert' }, failureLines(failure)),
    button(busy ? 'Signing in' : left ? `Wait ${left} s` : 'Sign in', signIn, { look: 'primary', blocked: reason }),
    note('This device stays signed in until you end that, or until you do not use it for 30 days. If you forgot the password, run `murmur password --forgot` on one of your computers.')));
}

// The pause is counted down while it can be seen.
setInterval(() => { if (state.phase === 'outside' && pauseLeft()) draw(); }, 1000);
