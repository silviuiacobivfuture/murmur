// Short parts of the settings that are on no other screen.

function sendingSettings(current) {
  const options = [[false, 'PROHIBIT', 'Standard'], [true, 'ARROW_UP', 'Faster']];
  return block({ key: 'sending' },
    h('div', { class: 'line wraps' }, word('Faster sending on poor connections', 'medium'), segmented('Way of sending', options, current, (fast) => {
      if (fast !== current && isOnline()) act({ kind: 'sending', path: 'sending', body: { fast } });
    })),
    // As in murmur-proto.
    note(`Files leave ${thisMachine()} much faster over Wi-Fi or mobile networks that lose packets. It can slow down other traffic on the same connection, and the method is not proven yet. Connections open again when you change it.`));
}

// As in murmur-core.
const POPUPS = {
  simple: 'A notification closes by itself, and a click opens murmur. You see the reason there before you decide.',
  buttons: 'Notifications have Allow and Deny. Quicker, but easier to press by mistake, and with dunst they open a menu that takes the keyboard.',
  off: 'No notifications. Agents wait until you open murmur or look at its status bar.',
};

function popupSettings(current) {
  const options = [['simple', 'BELL_RINGING', 'Simple'], ['buttons', 'SHIELD_CHECK', 'With buttons'], ['off', 'PROHIBIT', 'Off']];
  return block({ key: 'popups' },
    h('div', { class: 'line wraps' }, word(`Show them on ${thisMachine()}`, 'medium'), segmented('Notifications', options, current, (popups) => {
      if (popups !== current && isOnline()) act({ kind: 'popups', path: 'popups', body: { popups } });
    })),
    note(POPUPS[current]));
}

const letterSettings = () => block({ key: 'letters' }, h('div', { class: 'line wraps' }, word('Keys of one letter', 'medium'),
  segmented('Keys of one letter', [[true, 'KEYBOARD', 'On'], [false, 'PROHIBIT', 'Off']], prefs.letters, (letters) => {
    prefs.letters = letters;
    savePrefs();
    draw();
  })), note('For this browser only. Turn them off if you speak to this device instead of typing.'));
