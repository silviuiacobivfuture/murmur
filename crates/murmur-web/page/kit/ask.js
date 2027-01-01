// The sheet that shows what a change does before it happens. On a phone it has
// the whole screen. No letter says yes, and Enter does what has the focus, which
// is at first the choice that changes nothing.

// Opens with `openOverlay(askChange({ … }))`. All but title, yes and run are
// optional:
//   on      the machine that does it, said before the yes
//   changes [[what, before, after]]
//   code    what runs, in full
//   why     the reason given, and isAgent if an agent could have written it
//   effects { title, lines }, in plain words, or several of these
//   each    the exact list, if effects says it shorter; it is shown on request
//   also    more to show, and blocked, why yes cannot be said
//   rest    what stays as it is
//   typed   a text to type first, for what cannot be undone, and typedName
//   yes     the word of the main button, run what it does, isDanger its look
//   no      { label, run }, a refusal, which is not the same as "Not now"
const askChange = (about) => ({ kind: 'ask', isSheet: true, entered: '', view: askView, ...about });

const changeLine = ([what, before, after]) => h('p', { class: 'change' },
  h('span', { class: 'medium' }, what),
  h('span', { class: 'line wraps' }, before && [h('span', { class: 'hidden' }, 'from'), h('span', { class: 'soft' }, before),
    h('span', { class: 'arrow-between', 'aria-hidden': 'true' }, '→'),
    h('span', { class: 'hidden' }, 'to')], h('span', { class: 'strong' }, after)));

function askView(overlay) {
  const { on, changes = [], why, isAgent, effects, each, rest, code, typed, typedName = 'it', yes, no, run, isDanger, also } = overlay;
  const isTyped = !typed || overlay.entered.trim() === typed;
  const choose = (then) => () => {
    state.overlay = null;
    draw();
    then();
  };
  return [
    overlayTitle(overlay.title),
    h('div', { key: 'about', class: 'scroll ask-about' },
      changes.length > 0 && h('div', { class: 'well changes' }, changes.map(changeLine)),
      code && h('div', { class: 'well said' }, h('pre', { 'aria-label': 'The command' }, code)),
      why && h('div', { class: 'why' }, h('span', { class: 'faint' }, 'Why'), h('p', { class: 'text' }, why)),
      [each && overlay.isExact ? each : effects].flat().filter(Boolean).map(({ title, lines }) => h('div', { key: title, class: 'lines effects' }, h('p', { class: 'medium' }, title),
        h('ul', null, lines.map((text) => h('li', null, withCode(text)))))),
      each && line(button(overlay.isExact ? 'Show it in short' : 'Show each', () => {
        overlay.isExact = !overlay.isExact;
        draw();
      }, { id: 'ask-each' })),
      rest && note(`Still as before: ${rest}`),
      isAgent && h('p', { class: 'line top warn' }, icon('WARNING', 16, 'own'),
        h('span', null, 'An agent could have written this reason. Say yes only if you want it yourself.')),
      also,
      typed && checkedField('ask-typed', `Type ${typed} to go on`, overlay.entered, (value) => { overlay.entered = value; },
        { help: `This is the name of ${typedName}. It keeps you from doing this by mistake.` })),
    on && h('p', { key: 'on', class: 'line soft' }, icon('DESKTOP'), h('span', null, `This is done on ${on}.`)),
    h('div', { key: 'answers', class: 'line ends answers' },
      button('Not now', closeOverlay, { id: 'ask-later' }),
      no && button(no.label, choose(no.run), { id: 'ask-no' }),
      button(yes, choose(run), {
        id: 'ask-yes', look: isDanger ? 'danger' : 'primary',
        blocked: blocked() || overlay.blocked || (isTyped ? null : `Type ${typed} first`),
      })),
  ];
}
