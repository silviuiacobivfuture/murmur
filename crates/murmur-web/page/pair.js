// Shown until this phone is paired.

// Takes the code out of the address at once, so it does not stay in the
// browser's history.
function takeCode() {
  const code = codeIn(location.hash);
  if (!code) return;
  state.code = code;
  history.replaceState(null, '', '/');
}

const codeIn = (text) => (/#pair=([0-9a-f]{32,})$/.exec(text.trim()) || [])[1] || null;

function guessName() {
  const known = [[/iPhone/, 'iphone'], [/iPad/, 'ipad'], [/Pixel/, 'pixel'], [/Android/, 'android'],
    [/Mac/, 'mac'], [/Windows/, 'windows'], [/Linux/, 'linux']];
  return (known.find(([pattern]) => pattern.test(navigator.userAgent)) || [null, 'phone'])[1];
}

async function pair(event) {
  event.preventDefault();
  const name = toLabel(document.getElementById('phone-name').value) || guessName();
  const { code } = state;
  state.busy.add('pair');
  state.errors.delete('pair');
  draw();
  try {
    const welcome = await call('pair', { code, name });
    state.code = null;
    state.phase = 'loading';
    tell(`Paired as ${welcome.name}`);
    await reconnect();
  } catch (failure) {
    state.errors.set('pair', failure);
    // Without a connection the code is unused, so trying again can work.
    if (failure !== OFFLINE) {
      state.code = null;
      // Finds out whether this phone was already paired.
      await reconnect();
    }
  }
  state.busy.delete('pair');
  draw();
}

function useLink(event) {
  event.preventDefault();
  const code = codeIn(document.getElementById('pair-link').value);
  state.errors.delete('pair');
  if (code) state.code = code;
  else {
    state.errors.set('pair', {
      message: 'This is not a pairing link',
      why: 'A pairing link contains #pair= and a long code.',
      fix: 'copy the whole link that murmur shows on the computer',
    });
  }
  draw();
}

function pairView() {
  const failure = failureBox(state.errors.get('pair'));
  if (state.code) {
    return h('section', { key: 'pair', class: 'pairing' },
      h('h1', null, 'Pair this phone?'),
      h('p', null, 'It can then see what your agents do, answer approvals and write to them. You can revoke it on the computer at any time.'),
      h('form', { onsubmit: pair },
        h('label', { for: 'phone-name' }, 'Name for this phone'),
        h('input', { id: 'phone-name', type: 'text', value: guessName(), maxlength: 63, autocapitalize: 'none', autocomplete: 'off', spellcheck: 'false' }),
        failure,
        h('button', { class: 'main wide', disabled: state.busy.has('pair') }, state.busy.has('pair') ? 'Pairing…' : 'Pair this phone')));
  }
  return h('section', { key: 'unpaired', class: 'pairing' },
    h('h1', null, 'This phone is not paired.'),
    h('p', null, 'On the computer, open murmur and make a pairing code. Then scan it with this phone\u2019s camera. Each code works once, for 5 minutes.'),
    failure,
    h('form', { onsubmit: useLink },
      h('label', { for: 'pair-link' }, 'Or paste the pairing link'),
      h('input', { id: 'pair-link', type: 'text', inputmode: 'url', autocapitalize: 'none', autocomplete: 'off', spellcheck: 'false' }),
      h('button', { class: 'plain wide' }, 'Use this link')));
}
