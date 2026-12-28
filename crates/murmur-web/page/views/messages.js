// The messages of one conversation, the latest at the bottom.

// Messages added each time the start is reached.
const STEP = 60;

function messageList(who) {
  const all = sorted.byName.get(who) || [];
  if (!all.length) return noMessages(who);
  const entries = all.slice(-talk.shown);
  const more = all.length > entries.length || hasOlder();
  return h('div', {
    key: `messages ${who}`, id: 'messages', class: 'scroll edge messages', 'data-with': who, tabindex: 0,
    'aria-label': `Messages with ${titleOf(who)}`,
    onscroll: () => { if (more) moreMessages(); },
  },
  more && h('p', { key: 'more', class: 'earlier' }, log.failure
    ? button('Load earlier messages', () => {
      log.failure = null;
      loadOlder();
    }, { small: true, blocked: blocked() })
    : faint('Loading earlier messages')),
  entries.map((entry) => part('article', entry.key, messageSign(who, entry), () => messageView(who, entry))));
}

// Loads more when the start comes near.
function moreMessages() {
  const list = document.getElementById('messages');
  if (!list || list.scrollTop > 240) return;
  if (list.hasAttribute('data-work')) {
    moreWork(list.getAttribute('data-work'));
    return;
  }
  const all = sorted.byName.get(list.getAttribute('data-with')) || [];
  if (all.length > talk.shown) {
    talk.shown += STEP;
    draw();
  } else loadOlder();
}

function noMessages(who) {
  if (!log.loaded) return waitFor('Loading messages');
  if (hasOlder() && !log.failure) {
    loadOlder();
    return waitFor('Looking for earlier messages');
  }
  return empty('CHAT_TEXT', `No messages with ${titleOf(who)} yet`, whyNobody(who)
    ? 'You can write to it once an agent is in this team. Add one in Teams.'
    : "Write below. Your own messages are delivered without approval, unless the agent's policy is Inbox or Block.");
}

// What was visible before an update stays where it is, and the end stays at
// the end.
function noteScroll() {
  const list = document.getElementById('messages');
  if (!list) return null;
  const top = list.getBoundingClientRect().top;
  // Something was just opened there, and has to stay where it is.
  const { held } = work;
  work.held = false;
  const atEnd = !held && list.scrollHeight - list.scrollTop - list.clientHeight < 4;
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
  if (!before || before.list !== list || before.atEnd) list.scrollTop = list.scrollHeight;
  else if (before.anchor && before.anchor.isConnected) {
    const offset = before.anchor.getBoundingClientRect().top - list.getBoundingClientRect().top;
    list.scrollTop += offset - before.offset;
  }
  moreMessages();
}
