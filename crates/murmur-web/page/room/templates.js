// Templates for rooms: texts, roles and settings, to use, to keep, and to give away as a file.

// Those of the room and those that come with murmur, once they were read.
async function loadTemplates() {
  try {
    state.templates = (await call('asks/room', { ask: 'templates' })).templates;
  } catch {
    // A room works without any.
    state.templates = [];
  }
  draw();
}

function templatesCard(now) {
  const all = state.templates || [];
  return block({ key: 'templates' },
    setting('Template', 'Brings purpose, rules and roles. It replaces the texts above.', menuButton('room-template', 'Use a template', 'Use a template',
      all.map(({ template: { name, about } }) => [name, name, oneLine(about, 200)]), null, (name) => lookInto(name, now), guest() || (all.length ? null : 'There are no templates'))),
    all.filter(({ built_in: isBuiltIn }) => !isBuiltIn).map(({ template: { name } }) => h('div', { key: name, class: 'line' }, icon('FILE', 18), grow(word(name, 'medium'), faint('yours')),
      iconButton('TRASH', `Delete the template ${name}`, () => openOverlay(askChange({
        title: `Delete the template ${name}?`, yes: 'Delete', isDanger: true, rest: 'rooms that began with it.',
        run: () => act({ kind: 'template', name, path: 'asks/room', body: { ask: 'delete_template', name } }).then(loadTemplates),
      })), { blocked: blocked() }))),
    templateFiles(all));
}

// To keep one outside murmur, or to give it to somebody.
const templateFiles = (all) => setting('Templates as files', 'No agent, machine, project or key is in the file. Read the texts before you share it.', h('div', { class: 'line wraps' },
  menuButton('template-file', 'Save a template as a file', 'Save as a file', all.map(({ template: { name } }) => [name, name, '']), null, (name) => templateToFile(all.find(({ template }) => template.name === name).template), all.length ? null : 'There are no templates'),
  button('Add from a file', templateFromFile, { id: 'template-add', blocked: blocked() })));

// `by_human` is true only here, so it stays here.
const asFile = ({ by_human: _, ...template }) => `${JSON.stringify(template, null, 2)}\n`;
function templateToFile(template) {
  const link = document.createElement('a');
  link.download = `murmur-template-${template.name}.json`;
  link.href = URL.createObjectURL(new Blob([asFile(template)], { type: 'application/json' }));
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 60000);
  addDone(`Saved the template ${template.name} as a file`);
  draw();
}

// As in murmur-proto. What is larger is refused, so no more of it is read.
const MAX_TEMPLATE = 16 * 1024;

function templateFromFile() {
  const input = document.createElement('input');
  input.type = 'file';
  input.accept = '.json,application/json';
  input.addEventListener('change', () => input.files[0] && readTemplate(input.files[0]));
  input.click();
}

// murmur checks the file as in a terminal, and says what is in it. Nothing is kept yet.
async function readTemplate(file) {
  let bytes;
  try {
    bytes = [...new Uint8Array(await file.slice(0, MAX_TEMPLATE + 1).arrayBuffer())];
  } catch {
    addProblem('No template was added', { code: 'file.unusable', message: `${oneLine(file.name, 80)} cannot be used`, why: 'the browser could not read it', fix: 'choose the file again' });
    draw();
    return;
  }
  try {
    openOverlay(keepTemplate(await call('template', { bytes })));
  } catch (failure) {
    addProblem('No template was added', failure);
  }
  draw();
}

function keepTemplate({ template, parts }) {
  const { name } = template;
  const replace = isOwnTemplate(name);
  return askChange({
    title: replace ? `Replace your template ${name}?` : `Save the template ${name}?`, yes: replace ? 'Replace' : 'Save', isDanger: replace,
    effects: [
      { title: 'It is from a file:', lines: ['Agents of a room that uses it follow these texts. Read all of them first.'] },
      replace && { title: 'This is replaced:', lines: [`Your template ${name} is lost. Rooms that began with it stay.`] },
      ...parts.map(([title, lines]) => ({ title, lines: lines.map(clean) })),
    ],
    run: () => act({ kind: 'template', name, isNew: true, path: 'asks/room', body: { ask: 'save_template', from: { file: template }, replace } }).then(loadTemplates),
  });
}

const hasWishes = (name) => (state.templates || []).some(({ template }) => template.name === name && Object.values(template.wishes || {}).some(Boolean));

// All that it brings is shown before it is used. murmur reads it as one from a file.
async function lookInto(name, now) {
  try {
    const { template } = state.templates.find((one) => one.template.name === name);
    const { parts } = await call('template', { bytes: [...new TextEncoder().encode(asFile(template))] });
    openOverlay(useTemplate(name, now, parts));
  } catch (failure) {
    addProblem(`The template ${name} did not open`, failure);
  }
  draw();
}

function useTemplate(name, now, parts) {
  const lost = [...ROOM_TEXTS, ['rules', 'Rules']].filter(([key]) => (now[key] || {}).text).map(([, title]) => title);
  return askChange({
    title: `Use the template ${name}?`, yes: 'Use it', rest: 'agents, projects and messages.',
    effects: [lost.length > 0 && { title: 'This is replaced:', lines: lost }, hasWishes(name) && { title: 'Its settings:', lines: ['Each one waits for your yes in the Inbox. Until then it does not count.'] },
      ...parts.map(([title, lines]) => ({ title, lines: lines.map(clean) }))].filter(Boolean),
    run: () => act({ kind: 'use', name, path: 'asks/room', body: { ask: 'use_template', from: 'user', template: name } }),
  });
}

const isOwnTemplate = (name) => (state.templates || []).some((one) => !one.built_in && one.template.name === name);
const saveTemplate = () => nameEdit({
  title: 'Save as a template', what: 'template', now: null, label: 'Save', aboutLabel: 'What is it for?', replaces: isOwnTemplate,
  taken: (state.templates || []).filter((one) => one.built_in).map(({ template }) => template.name),
  help: (name) => (isOwnTemplate(name) ? `Your template ${name} is lost. Rooms that began with it stay.` : 'It has the texts, roles, limits and settings. No agent, project, PIN, password or message is in it.'),
  save: (name, about) => act({ kind: 'template', name, isNew: true, path: 'asks/room', body: { ask: 'save_template', from: { room: { name, about: about || `Like ${state.status.room}` } }, replace: isOwnTemplate(name) } }).then(loadTemplates),
});

Object.assign(CARD_TEXTS, {
  template: [({ name }) => `The template ${name} is unchanged`, ({ name, isNew }) => (isNew ? `Saved the template ${name}` : `Deleted the template ${name}`)],
});
