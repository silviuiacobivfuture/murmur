// The commands that ran in an agent, between the messages of its chat.

const runsOf = (who) => {
  const seat = seatOf(who);
  if (!seat || isLockedSeat(seat)) return [];
  const { state: now } = aboutSeat(seat);
  return ((now && now.runs) || []).map((run) => ({ at: run.at, key: `run ${run.id}`, typed: `/${run.command}${run.words ? ` ${run.words}` : ''}`, view: () => runView(run, () => putAgain(who, run)) }));
};

// A screen that was never opened with the PIN does not hide that there is something.
const lockedRuns = (who) => {
  const seat = seatOf(who);
  return seat && seat.mark > 0 && isLockedSeat(seat) && h('p', { key: 'runs-locked', class: 'line small soft' }, icon('LOCK', 14), 'Your PIN shows the commands that ran here.', button('Unlock', toggleLock, { small: true }));
};

function putAgain(who, { command, words }) {
  const draft = draftFor(who);
  if (!isEmptyDraft(draft)) {
    addDone('There is a text in the field already');
    notices.done.isNo = true;
    draw();
    return;
  }
  draft.text = `/${command}${words ? ` ${words}` : ' '}`;
  talk.drafts.set(who, draft);
  wantFocus('composer');
}

function runView({ id, command, words, at: began, by, state: how }, again) {
  const { done, failed } = how;
  const [glyph, tone, text] = (done && ['CHECK_CIRCLE', 'good', 'Done']) || (failed && ['WARNING_CIRCLE', 'bad', 'It did not work'])
    || (how === 'works' ? ['LIGHTNING', 'agent', 'The agent works on it'] : ['HOURGLASS', 'soft', 'Runs when the turn of the agent is over']);
  const said = done && clean(done.text || '').trim();
  return h('article', { key: `run ${id}`, class: 'message mine run', 'data-message': '', 'data-item': `run ${id}`, tabindex: -1 },
    h('p', { class: 'small soft' }, `${by ? oneLine(by, 40) : 'You'}, ${when(began)}`),
    h('p', { class: 'text run-line' }, clean(`/${command}${words ? ` ${words}` : ''}`)),
    h('div', { class: 'line wraps', role: 'status' }, badge(glyph, text, tone)),
    said && h('div', { class: 'run-said' }, chat.made ? chat.made.paintText(said) : said),
    done && !said && note('It said nothing.'),
    done && done.is_cut && note('This is only the beginning. The terminal of the agent has all of it.'),
    failed && [failureLines(failed.failure), again && line(button('Put it in the field again', again, { small: true }))]);
}

// For a chat with an agent of somebody else.
function sharedRuns(seat) {
  const { state: now } = aboutSeat(seat);
  return now ? now.runs.map((run) => runView(run, null)) : null;
}
