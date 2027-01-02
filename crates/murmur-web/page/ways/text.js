// Puts a text on the shared clipboard. A phone has no keys for that, so a link or a code
// on it had no way to a computer.

// The keys of the machine that serves this page, by what they do. They are asked for once.
const keysHere = { of: null, all: null, stream: null };

async function learnKeys() {
  const machine = thisMachine();
  if (!machine || keysHere.of === machine) return;
  Object.assign(keysHere, { of: machine, all: null, stream: null });
  try {
    const { local } = await call('asks/control', { ask: 'look', machine }, 80000);
    const { keys: found } = local || {};
    keysHere.stream = (found && found.stream) || null;
    if (found && found.installed && found.loaded !== false) keysHere.all = new Map(found.keys.map((one) => [one.action, one.keys]));
  } catch {
    // The words then name no keys.
  }
  draw();
}

// Such as "Super+Alt+V", or null if nobody set them up or they are not known.
function keysFor(what) {
  learnKeys();
  return (keysHere.all && keysHere.all.get(what)) || null;
}

// What to know about them, if Moonlight or Sunshine is used on that machine.
function streamHere() {
  learnKeys();
  return keysHere.stream;
}

const howToPaste = () => {
  const pressed = keysFor('paste');
  return pressed ? `On ${thisMachine()}, press ${pressed} to paste it` : 'On a computer, press its keys for paste, or open Clipboard and press Copy';
};

const textSheet = () => ({ kind: 'share-text', isSheet: true, text: '', failure: null, waiting: false, view: textView });
OVERLAY_FOCUS['share-text'] = () => 'shared-text';
const openText = () => openOverlay(textSheet());

function textView(overlay) {
  const { text, failure, waiting } = overlay;
  const missing = (waiting && 'It is on its way') || (!text.trim() && 'Write or paste a text first') || null;
  const reason = blocked() || missing;
  const send = () => {
    if (reason) return;
    Object.assign(overlay, { failure: null, waiting: true });
    // The sheet keeps the text and says what failed, see `refused`.
    overlay.sent = { kind: 'clip', path: 'clip', body: { text } };
    act(overlay.sent);
  };
  overlay.submit = (isCommand) => { if (isCommand) send(); };
  return [
    overlayTitle('Share a text'),
    h('label', { key: 'text', class: 'checked' }, h('span', { class: 'small medium' }, 'Text'),
      h('span', { class: 'well field long-field' }, h('textarea', { id: 'shared-text', rows: 6, value: text, oninput: (event) => {
        overlay.text = event.target.value;
        draw();
      } })),
      h('span', { class: 'small soft' }, `It goes to the clipboard of all your machines. ${howToPaste()}.`)),
    failure && h('div', { key: 'failure', role: 'alert' }, failureLines(failure)),
    overlayButtons(button(waiting ? 'Sharing' : 'Share', send, { look: 'primary', blocked: reason, tip: 'Ctrl+Enter' })),
  ];
}

CARD_TEXTS.clip = [() => 'The text was not put on the clipboard', () => `Shared. ${howToPaste()}`];
