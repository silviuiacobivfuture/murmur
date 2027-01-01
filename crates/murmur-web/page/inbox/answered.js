// What was answered in the last minutes, by whom and where, so that nothing just
// vanishes from the list.

const KEPT_ANSWERED = 10 * MINUTE;
const MAX_ANSWERED = 20;

const byHuman = ({ other_human: human, by_guest: guest, machine }) => `${human || guest ? clean(human || guest) : 'you'} on ${machine}`;
const CLOSED = {
  terminal: 'Answered in its terminal',
  cancelled: 'Not needed any more: the agent was stopped, or it went on without an answer',
  expired: 'Denied, because nobody answered within 10 minutes',
};

// How something ended that was not answered here, from the history of the shown room.
function howEnded({ room, what: { kind, item } }) {
  const unknown = 'Settled on another screen';
  if (room !== here.id || !item) return unknown;
  const key = idOf(item.id);
  const last = (fits) => log.sorted.findLast(({ event }) => fits(event));
  if (kind === 'dialog') {
    const how = endOf(key);
    if (typeof how === 'string') return CLOSED[how] || unknown;
    const answer = how && how.murmur && log.items.get(idOf(how.murmur));
    return answer ? `Answered by ${byHuman(answer)}` : unknown;
  }
  if (kind === 'question') {
    const answer = last(({ message }) => message && message.reply_to && idOf(message.reply_to) === key);
    return answer ? `Answered by ${byHuman(answer)}` : unknown;
  }
  const decided = last(({ decision }) => decision && idOf(decision.message) === key);
  if (decided) return `${decided.event.decision.allow ? 'Allowed' : 'Denied'} by ${byHuman(decided)}`;
  const { state: now } = log.items.get(key) || {};
  return now === 'rejected' ? `Denied on ${item.machine}` : unknown;
}

const answeredNow = () => inbox.answered.filter(({ at: since }) => Date.now() - since < KEPT_ANSWERED);

function answeredPart() {
  const all = answeredNow();
  if (!all.length) return null;
  return section('answered', 'Answered', null, note('They stay here for 10 minutes.'),
    block({ class: 'rows' }, all.slice(0, MAX_ANSWERED).map((one) => {
      const { entry, at: since, said } = one;
      const who = whoWaits(entry.what);
      const title = titleOfWaiting(entry);
      const how = said || howEnded(entry);
      const text = [h('span', { class: 'lines grow' }, h('span', { class: 'line' }, word(title, 'grow'), h('span', { class: 'faint' }, when(since + state.skew))),
        h('span', { class: 'small soft two-lines' }, how), whoseRoom(entry.room, entry.room_name))];
      const mark = icon(/^(Denied|Refused|You said no)/.test(how) ? 'X_CIRCLE' : 'CHECK_CIRCLE', 18, 'plain');
      const key = `answered ${keyOf(entry)}`;
      return who ? homeRow(entry.room, { key, name: `${title}: ${how}` }, () => goTo({ room: entry.room, view: 'Work', who }), mark, text) : h('div', { key, class: 'row bleed still' }, mark, text);
    })));
}
