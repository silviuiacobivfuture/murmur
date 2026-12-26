// The paste that is going on, or that was interrupted and can continue.

function pasteCard() {
  const { paste } = state.status;
  if (!paste) return null;
  const running = paste.state === 'running';
  const waiting = paste.state === 'waiting';
  const title = running ? `Pasting from ${paste.from}` : `The paste from ${paste.from} was interrupted`;
  const resume = () => act({ kind: 'resume', path: 'paste', body: { resume: true } });
  const forget = () => act({ kind: 'forget', path: 'paste', body: { resume: false } });
  return card({ key: 'paste', class: 'pasting', 'aria-label': title },
    line(icon('CLIPBOARD_TEXT', 18, 'accent'), grow(word(title, 'medium')),
      !running && button('Give up', forget, { small: true, blocked: blocked() }),
      !running && button('Continue', resume, {
        small: true, look: 'primary', blocked: blocked() || (waiting && `${paste.from} is not online`),
      })),
    faint(`${oneLine(paste.names.join(', '), 160)} · ${size(paste.done)} of ${size(paste.total)} is here`),
    progress(paste.done / Math.max(paste.total, 1), title),
    !running && note(pasteNote(paste, waiting)));
}

function pasteNote({ from, is_old: isOld }, waiting) {
  const text = waiting
    ? `The rest is not here yet, and ${from} is not online. You can continue once it is back.`
    : `Everything is still there. Continue fetches the rest and puts it on the clipboard of ${thisMachine()}.`;
  return isOld ? `${text} You copied something else since.` : text;
}
