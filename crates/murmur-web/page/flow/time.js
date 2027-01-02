// Where the time of a project went, and its one largest loss. All of it is about tasks, and
// none about an agent.

const SPENT_WORDS = [['waiting', 'Waiting'], ['work', 'Work'], ['test', 'Test'], ['review', 'Review'], ['you', 'Waiting for you']];

function spentPart({ time, rules }) {
  if (!time || rules.preset === 'off') return null;
  const { tasks, spent, loss } = time;
  const most = Math.max(...SPENT_WORDS.map(([on]) => spent[on] || 0), 1);
  return section('spent', 'Where the time went', null, note(`${plural(tasks, 'task', 'tasks')} of the last 14 days`),
    loss && h('div', { key: 'loss', class: 'notice' }, h('div', { class: 'line top' }, icon('HOURGLASS', 20, 'warn'),
      h('div', { class: 'lines grow' }, h('p', { class: 'strong' }, 'The largest loss'), h('p', null, `${clean(loss.words)} That is ${loss.percent} of 100 parts.`), h('p', { class: 'small soft' }, clean(loss.fix))))),
    h('dl', { class: 'spent-parts' }, SPENT_WORDS.map(([on, name]) => h('div', { key: on, class: 'line' }, h('dt', { class: 'small soft spent-name' }, name),
      h('dd', { class: 'line grow' }, h('span', { class: `spent-bar ${on === 'work' ? 'is-work' : ''}`, 'aria-hidden': 'true', css: { 'flex-grow': (spent[on] || 0) / most } }), h('span', { class: 'small medium spent-time' }, spent[on] ? longSpan(spent[on]) : 'None'))))));
}

// As `long` in murmur-proto.
function longSpan(millis) {
  const [days, hours, minutes] = [Math.floor(millis / DAY), Math.floor((millis % DAY) / HOUR), Math.floor((millis % HOUR) / MINUTE)];
  const parts = days ? [plural(days, 'day', 'days'), hours && `${hours} h`] : [hours && `${hours} h`, minutes && `${minutes} min`];
  return parts.filter(Boolean).join(' ') || 'less than a minute';
}
