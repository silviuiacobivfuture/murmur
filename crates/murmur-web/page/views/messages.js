// Where one is in the messages of a conversation. The list itself is in `chat/list.js`.

// Messages added each time the start is reached.
const STEP = 60;

// Loads more when the start comes near.
function moreMessages() {
  const list = document.getElementById('messages');
  if (!list || list.scrollTop > 240 || list.hasAttribute('data-shared')) return;
  if (list.hasAttribute('data-work')) {
    workScript.made?.moreWork(list.getAttribute('data-work'));
    return;
  }
  const all = sorted.byName.get(list.getAttribute('data-with')) || [];
  if (all.length > talk.shown) {
    talk.shown += STEP;
    draw();
  } else loadOlder();
}

// What was visible before an update stays where it is, and the end stays at
// the end.
// Resting at the end lasts until the Human scrolls up. A picture that arrives and the
// keyboard of a phone do not end it.
const isAtEndOf = (list) => list.scrollHeight - list.scrollTop - list.clientHeight < 4;
function noteRest(list) {
  if (isAtEndOf(list)) talk.rests = true;
  else if (list.scrollTop < talk.top - 1) talk.rests = false;
  talk.top = list.scrollTop;
}
function stayAtEnd() {
  const list = document.getElementById('messages');
  if (list && talk.rests && list.hasAttribute('data-with')) list.scrollTop = list.scrollHeight;
}

// What is opened between the messages stays where it was pressed, also at the end.
function holdChat() {
  work.held = true;
  talk.rests = false;
}

function noteScroll() {
  const list = document.getElementById('messages');
  if (!list) return null;
  const top = list.getBoundingClientRect().top;
  // Something was just opened there, and has to stay where it is.
  const { held } = work;
  work.held = false;
  const atEnd = !held && (isAtEndOf(list) || (talk.rests && list.hasAttribute('data-with')));
  // Of parts inside each other, the one that begins on the screen.
  const anchor = !atEnd && [...list.querySelectorAll('[data-message]')].find((part) => {
    const place = part.getBoundingClientRect();
    return place.bottom > top && (place.top >= top || !part.querySelector('[data-message]'));
  });
  return {
    list,
    atEnd,
    anchor,
    offset: anchor && anchor.getBoundingClientRect().top - top,
  };
}

function keepScroll(before) {
  const list = document.getElementById('messages');
  if (!list) return;
  const wanted = talk.jump && [...list.querySelectorAll('[data-item]')].find((one) => one.getAttribute('data-item') === talk.jump);
  if (wanted) {
    talk.jump = null;
    wanted.scrollIntoView({ block: 'center' });
    talk.away = list.scrollHeight - list.scrollTop - list.clientHeight > 160;
    if (!isTyping()) wanted.focus({ preventScroll: true });
  } else if (!before || before.list !== list) {
    list.scrollTop = list.scrollHeight;
    // The first new one is at the top, if not all of them fit.
    const first = document.getElementById('first-new');
    if (first) list.scrollTop = Math.min(list.scrollTop, first.offsetTop - 12);
    talk.rests = isAtEndOf(list);
    talk.top = list.scrollTop;
  } else if (before.atEnd) list.scrollTop = list.scrollHeight;
  else if (before.anchor && before.anchor.isConnected) {
    const offset = before.anchor.getBoundingClientRect().top - list.getBoundingClientRect().top;
    list.scrollTop += offset - before.offset;
  }
  moreMessages();
}
