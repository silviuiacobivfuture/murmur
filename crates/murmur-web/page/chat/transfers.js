// Files, clips and messages moving between machines.

const MOVING = { message: 'Message', clip: 'Clipboard', file: 'File' };
const transferTitle = (transfer) => oneLine(transfer.name, 120) || MOVING[transfer.what];

function transfersView() {
  const over = state.transfers.filter(isOver);
  const active = state.transfers.filter((transfer) => !isOver(transfer));
  const group = (title, list) => list.length > 0 && h('section', { key: title, class: 'group' },
    heading(title), block(null, list.map((transfer, index) => transferLine(transfer, index))));
  return [
    header('Transfers', active.length ? `${active.length} in progress` : 'Nothing is moving now'),
    parts('Clipboard'),
    uploadLine(),
    state.transfers.length
      ? column('transfers', WIDEST, group('In progress', active), group('Finished', over))
      : empty('ARROWS_DOWN_UP', 'No transfers yet',
        `Files on their way to or from another machine appear here with their progress. ${isTouch.matches
          ? 'Attach a file to a message to send it.' : 'To send a file, drop it anywhere on this page.'}`),
  ];
}

CARD_TEXTS.transfer = [({ name, body }) => (body.again ? `${name} is not fetched again` : `${name} was not stopped`), ({ name, body }) => (body.again ? `Fetching the rest of ${name}` : `Stopped ${name}`)];
const askTransfer = ({ id }, title, again) => act({ kind: 'transfer', name: title, path: 'transfer', body: { id, again } });

// A file that is fetched again is a new line, the newest first.
const isFetchedAgain = (transfer) => state.transfers.slice(0, state.transfers.indexOf(transfer))
  .some((newer) => newer.what === 'file' && newer.name === transfer.name && newer.machine === transfer.machine && newer.direction === transfer.direction);

function whyStopped({ cancelled }, sending, mayRetry) {
  if (cancelled) return mayRetry ? 'You stopped it. The parts that arrived are kept.' : 'You stopped it.';
  if (sending) return 'It stopped before it was complete. The other machine fetches the rest when it is connected again.';
  return `It stopped before it was complete. Check that the other machine is online.${mayRetry ? ' Then try again. murmur skips the parts that arrived.' : ''}`;
}

const asSentence = (text) => {
  const words = clean(text).trim().replace(/\.+$/, '');
  return `${words.charAt(0).toUpperCase()}${words.slice(1)}.`;
};

// An older murmur does not say why.
function stoppedWhy(transfer, share, sending, mayRetry) {
  const { why } = transfer;
  if (!why) return note(whyStopped(transfer, sending, mayRetry));
  return h('div', { class: 'lines' },
    h('p', { class: 'medium wrapped' }, `Stopped at ${Math.floor(share * 100)}%: ${clean(why.message)}`),
    note(`${asSentence(why.why)} ${asSentence(why.fix)}`),
    mayRetry && transfer.done > 0 && note('What arrived is kept. "Try again" goes on from there.'));
}

function transferLine(transfer, index) {
  const sending = transfer.direction === 'sending';
  const share = transfer.done / Math.max(transfer.total, 1);
  const finished = isOver(transfer) && !transfer.failed;
  const [verb, done] = sending ? ['Sending', 'Sent'] : ['Receiving', 'Received'];
  const doing = transfer.failed ? 'Stopped going' : (finished ? done : verb);
  const amount = finished ? size(transfer.total) : `${size(transfer.done)} of ${size(transfer.total)}`;
  let mark = h('span', { class: 'medium' }, `${Math.floor(share * 100)}%`);
  const isFile = transfer.what === 'file';
  const mayRetry = transfer.failed && isFile && !sending && !isFetchedAgain(transfer);
  if (transfer.failed) mark = transfer.cancelled ? badge('X_CIRCLE', 'Stopped', 'plain') : badge('X_CIRCLE', 'Failed', 'bad');
  else if (finished) mark = badge('CHECK_CIRCLE', 'Done', 'good');
  const title = transferTitle(transfer);
  return h('div', { key: `transfer ${transfer.id}`, class: 'transfer' },
    h('div', { class: 'line' }, icon(sending ? 'ARROW_UP' : 'ARROW_DOWN', 18),
      finished && transfer.picture && pictureView(transfer.picture, transfer.name, 'tiny'),
      h('div', { class: 'lines grow' }, word(title, 'medium', oneLine(transfer.name, 400) || null),
        faint(`${doing} ${sending ? 'to' : 'from'} ${transfer.machine} · ${amount}`)),
      mark,
      isFile && !isOver(transfer) && iconButton('X', `Stop ${oneLine(transfer.name, 60)}`, () => askTransfer(transfer, transferTitle(transfer), false), { blocked: blocked() })),
    transfer.failed && stoppedWhy(transfer, share, sending, mayRetry),
    mayRetry && h('div', { class: 'line' }, button('Try again', () => askTransfer(transfer, title, true), { icon: 'ARROWS_CLOCKWISE', small: true, blocked: blocked(), 'aria-label': `Try again: ${title}` })),
    !transfer.failed && !finished && progress(share, title));
}
