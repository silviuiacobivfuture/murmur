// The one line above every view: what is wrong or waits, the most urgent first, and
// how much more waits for an answer. Everything about it is where the line leads.

// Each has an icon, a tone, what it is, what a press does, and the word for that.
function topThings() {
  const things = [];
  if (state.connection === 'offline' && state.status) {
    things.push(awayLine() || ['PLUGS', 'bad', `Not connected. You see how it was ${when(state.seen)}`, () => openOverlay(problemSheet('offline')), 'Why']);
  }
  for (const problem of notices.problems) things.push(['WARNING_CIRCLE', 'bad', problem.title, () => openOverlay(problemSheet(problem)), 'Look at it', problem.isPlain && problem.fix]);
  const isElsewhere = state.view !== 'Home' && !layout.isOpen;
  if (isElsewhere || layout.isOpen) for (const { request, room } of takeovers()) things.push(['ARROWS_LEFT_RIGHT', 'warn', takeoverTitle(request, room), () => openOverlay({ kind: 'takeover', key: idOf(request.id) }), 'Answer']);
  // The other layout has a line of its own for each that belongs to no agent.
  if (isElsewhere) {
    for (const entry of blocking().filter(({ what }) => !(what.item && isAnswering(what.item)))) {
      const place = rooms().length > 1 ? ` · ${entry.room_name}` : '';
      things.push([iconOfWaiting(entry), 'warn', `${titleOfWaiting(entry)}${place}`, () => openWaitingCard(entry), 'Answer']);
    }
  }
  const stand = standInText();
  if (stand) things.push(['DESKTOP', 'warn', stand, () => openPart('machines'), 'Look at it']);
  return things;
}

const iconOfWaiting = ({ what: { kind, item } }) => {
  if (kind === 'versions') return 'ARROWS_CLOCKWISE';
  return kind === 'dialog' && askOf(item).permission ? 'SHIELD_CHECK' : 'BELL_RINGING';
};

function topLine() {
  const [first, ...more] = topThings();
  if (!first) return null;
  const [glyph, tone, text, open, label, fix = null] = first;
  const waits = more.filter(([, , , , does]) => does === 'Answer').length;
  // On a phone the question needs the room, and the bar below has the number.
  const rest = waits > 0 && !isPhone() && `${waits}${inbox.more ? '+' : ''} ${label === 'Answer' ? 'more ' : ''}in the Inbox`;
  return h('div', { key: 'top line', class: 'topline' },
    h('button', {
      type: 'button', class: `top-first ${fix ? 'whole' : ''}`, 'data-tip': text, 'aria-label': `${text}${text.endsWith('?') ? '' : '.'} ${fix ? `${sentence(unmarked(fix))}. ` : ''}${label}`, onclick: open,
    }, icon(glyph, 18, tone), fix ? h('span', { class: 'lines grow' }, h('span', { class: 'medium' }, text), h('span', { class: 'small soft' }, withCode(sentence(fix)))) : word(text, 'medium grow'),
    h('span', { class: 'accent medium' }, label)),
    rest && button(rest, () => openView('Home'), { look: 'bare', small: true }));
}

// Everything about one problem: what, why and what to do. `about` is the problem, or
// `offline` for the connection.
const problemSheet = (about) => ({ kind: 'problem', about, view: problemView });

function problemView({ about }) {
  const isAway = about === 'offline';
  if (isAway && state.connection !== 'offline') return null;
  const failure = isAway ? (state.turnedOff ? TURNED_OFF : state.offline) : about;
  const title = isAway ? 'Not connected' : about.title;
  const rest = notices.problems.length - 1;
  return [
    overlayTitle(title),
    failureFacts(failure),
    isAway && note('This is the last known state. murmur connects again by itself, and text that is not sent is kept.'),
    !isAway && rest > 0 && note(`${plural(rest, 'more problem', 'more problems')} after this one.`),
    h('div', { class: 'line ends' }, button('Copy', () => copyText(failureText(title, failure), 'Copied the error'), { icon: 'COPY', id: 'problem-copy' }),
      isAway ? button('Try now', retryNow, { look: 'primary' }) : button('Dismiss', () => {
        dismissProblem(about);
        if (notices.problems.length) openOverlay(problemSheet(notices.problems[0]));
        else closeOverlay();
      }, { look: 'primary' })),
  ];
}

const failureText = (title, failure) => `${title}\n${clean(`${codedMessage(failure)}\nWhy: ${failure.why}\nFix: ${failure.fix}`)}`;
const codedMessage = ({ message, code }) => `${message}${code ? ` [${code}]` : ''}`;
const failureFacts = (failure) => h('dl', { class: 'details' }, [['What', codedMessage(failure)], ['Why', failure.why], ['Fix', failure.fix]].map(([name, detail]) =>
  h('div', null, h('dt', null, name), h('dd', null, withCode(detail)))));

// In place of a view that cannot be shown: what failed, why, and to try again.
const failedView = (title, failure, again, ...more) => h('div', { key: `failed ${title}`, class: 'empty', role: 'alert' }, drawnFor('WARNING'),
  h('h2', { class: 'heading' }, title), note(`${codedMessage(failure)}. ${failure.why}`), note(failure.fix),
  line(button('Try again', again, { look: 'primary' }), ...more));
