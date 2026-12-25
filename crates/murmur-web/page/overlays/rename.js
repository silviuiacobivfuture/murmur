// Gives a machine another name.

// The name can change while this is open; the key cannot.
const rename = (machine) => ({ kind: 'rename', machine: hex(machine.id), name: machine.name });

function renameView(overlay) {
  const machine = machineById(overlay.machine);
  if (!machine) return null;
  const from = machine.name;
  const name = overlay.name.trim();
  const problem = nameProblem(name, from);
  const reason = blocked() || problem;
  overlay.submit = () => {
    if (reason) return;
    state.overlay = null;
    act({ kind: 'rename', from, to: name, path: 'machine', body: { machine: from, name } });
  };
  return [
    overlayTitle(`Rename ${from}`),
    field('machine-name', 'New name', overlay.name, (value) => { overlay.name = value; }),
    problem && name && name !== from
      ? h('p', { class: 'small warn', role: 'alert' }, problem)
      : faint(`Its agents become agent@${name}`),
    overlayButtons(button('Rename', overlay.submit, { look: 'primary', blocked: reason })),
  ];
}

function nameProblem(name, from) {
  if (!isLabel(name)) return LABEL_RULE;
  if (name === from) return 'This is its name already';
  return machines().some((machine) => machine.name === name) ? 'Another machine has this name' : null;
}
