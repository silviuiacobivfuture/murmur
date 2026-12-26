// The messages of one conversation, the latest at the bottom.

// Messages added each time the start is reached.
const STEP = 60;

function messageList(who) {
  const all = sorted.byName.get(who) || [];
  if (!all.length) return noMessages(who);
  const entries = all.slice(-talk.shown);
  const more = all.length > entries.length || hasOlder();
  return h('div', {
    key: `messages ${who}`, id: 'messages', class: 'scroll messages', 'data-with': who, tabindex: 0,
    'aria-label': `Messages with ${titleOf(who)}`,
    onscroll: () => { if (more) moreMessages(); },
  },
  more && h('p', { key: 'more', class: 'earlier' }, log.failure
    ? button('Load earlier messages', () => {
      log.failure = null;
      loadOlder();
    }, { small: true, blocked: blocked() })
    : faint('Loading earlier messages')),
  entries.map((entry) => messageView(who, entry)));
}

// Loads more when the start comes near.
function moreMessages() {
  const list = document.getElementById('messages');
  if (!list || list.scrollTop > 240) return;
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
  const anchor = [...list.children].find((child) =>
    child.hasAttribute('data-message') && child.getBoundingClientRect().bottom > top);
  return {
    list,
    atEnd: list.scrollHeight - list.scrollTop - list.clientHeight < 4,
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
