// Asks before something is lost.

const askFirst = (title, body, label, action) => ({ kind: 'confirm', title, body, label, action });

function confirmView(overlay) {
  const go = () => {
    state.overlay = null;
    act(overlay.action);
  };
  return [
    overlayTitle(overlay.title),
    note(overlay.body),
    overlayButtons(button(overlay.label, go, { look: 'danger', blocked: blocked() })),
  ];
}
