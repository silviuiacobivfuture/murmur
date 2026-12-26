// What the other Humans in the session call this one.

function nameView(overlay) {
  const name = overlay.name.trim();
  const wrong = isLabel(name) ? null : LABEL_RULE;
  const reason = blocked() || wrong;
  overlay.submit = () => {
    if (reason) return;
    state.overlay = null;
    act({ kind: 'name', name, path: 'name', body: { name } });
  };
  return [
    overlayTitle('Your name in this session'),
    note('The other Humans see it, also next to your machines, agents and messages.'),
    field('your-name', 'Your name, such as ann', overlay.name, (value) => { overlay.name = value; }),
    wrong && name && h('p', { key: 'wrong', class: 'small warn', role: 'alert' }, wrong),
    overlayButtons(button('Save', overlay.submit, { look: 'primary', blocked: reason })),
  ];
}
