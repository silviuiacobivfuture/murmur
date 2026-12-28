// Files, clips and messages moving between machines.

const MOVING = { message: 'Message', clip: 'Clipboard', file: 'File' };
const transferTitle = (transfer) => oneLine(transfer.name, 120) || MOVING[transfer.what];

function transfersView() {
  const over = state.transfers.filter(isOver);
  const active = state.transfers.filter((transfer) => !isOver(transfer));
  const group = (title, list) => list.length > 0 && h('section', { key: title, class: 'group' },
    heading(title), card(null, list.map((transfer, index) => transferLine(transfer, index))));
  return [
    header('Transfers', active.length ? `${active.length} in progress` : 'Nothing is moving now'),
    parts('Clipboard'),
    uploadLine(),
    state.transfers.length
      ? column('transfers', WIDEST, group('In progress', active), group('Finished', over))
      : empty('ARROWS_DOWN_UP', 'No transfers yet',
        `Files on their way to or from another machine appear here with their progress. ${isTouch.matches
          ? 'Attach a file to a message to send it.' : 'Drop a file anywhere on this page to send it.'}`),
  ];
}

function transferLine(transfer, index) {
  const sending = transfer.direction === 'sending';
  const share = transfer.done / Math.max(transfer.total, 1);
  const finished = isOver(transfer) && !transfer.failed;
  const [verb, done] = sending ? ['Sending', 'Sent'] : ['Receiving', 'Received'];
  const doing = transfer.failed ? 'Stopped going' : (finished ? done : verb);
  const amount = finished ? size(transfer.total) : `${size(transfer.done)} of ${size(transfer.total)}`;
  let mark = h('span', { class: 'medium' }, `${Math.floor(share * 100)}%`);
  if (transfer.failed) mark = badge('X_CIRCLE', 'Failed', 'bad');
  else if (finished) mark = badge('CHECK_CIRCLE', 'Done', 'good');
  const title = transferTitle(transfer);
  return h('div', { key: `transfer ${transfer.id}`, class: 'transfer' },
    index > 0 && divider(),
    h('div', { class: 'line' }, icon(sending ? 'ARROW_UP' : 'ARROW_DOWN', 18),
      finished && transfer.picture && pictureView(transfer.picture, transfer.name, 'tiny'),
      h('div', { class: 'lines grow' }, word(title, 'medium', oneLine(transfer.name, 400) || null),
        faint(`${doing} ${sending ? 'to' : 'from'} ${transfer.machine} · ${amount}`)),
      mark),
    transfer.failed && note('It stopped before it was complete. Check that the other machine is online, then send it again; parts that arrived are not sent twice.'),
    !transfer.failed && !finished && progress(share, title));
}
