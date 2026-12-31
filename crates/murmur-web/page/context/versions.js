// Older versions of a text: who wrote each, where and when, what it would change, and
// the way back to it.

const writerOf = (by, machine) => (by && by.agent ? `${by.agent}@${machine || 'a machine that left'}` : by === 'human' ? 'You' : `Somebody on ${machine || 'a machine that left'}`);

function versionsPart(doc) {
  const { versions } = doc.info;
  const found = versions.find(({ id }) => id === doc.version);
  if (found) return oldText(doc, found);
  return h('div', { key: 'part', id: 'scroll-text', class: 'scroll text-part' },
    versions.length ? h('div', { key: 'list', class: 'rows' }, versions.map((one, index) => textVersion(doc, one, index)))
      : note('Nobody wrote this text yet. Each saved text appears here.'),
    versions.length > 0 && note('murmur keeps the last 20. Going back makes a new version, so nothing is lost.'));
}

function textVersion(doc, one, index) {
  const { by, machine, at: time, from, unseen, text } = one;
  const who = `${writerOf(by, machine)}, ${when(time)}`;
  const about = [by === 'human' && machine && `on ${machine}`, from && `proposed by ${oneLine(from, 60)}`, text ? `${lettersOf(text)} characters` : 'removed'].filter(Boolean).join(' · ');
  const open = () => {
    doc.version = one.id;
    draw();
  };
  return row({ key: one.id, height: null, bleed: true, leads: true, class: 'row bleed text-version', name: `${index ? '' : 'The text of now: '}${who}, ${about}` }, open,
    icon(index ? 'CLOCK' : 'CHECK_CIRCLE', 18, index ? 'plain' : 'good'),
    h('span', { class: 'lines grow' }, h('span', { class: 'medium' }, who), h('span', { class: 'small soft' }, about),
      unseen && h('span', { class: 'line small warn' }, icon('WARNING', 14, 'own'), 'Written at the same time as the one below')),
    !index && h('span', { class: 'small good' }, 'Counts now'));
}

function oldText(doc, one) {
  const isNow = one.id === nowOf(doc).id;
  const back = () => {
    doc.version = null;
    draw();
  };
  const restore = () => changeText(doc, { ask: 'back', of: doc.of, version: one.id }, {
    kind: 'context-back', when: whenItCounts(doc.of), after: () => {
      Object.assign(doc, { version: null, draft: null });
      readText(doc);
    },
  });
  return h('div', { key: 'old', id: 'scroll-text', class: 'scroll text-part' },
    h('div', { class: 'line wraps' }, button('All versions', back, { icon: 'ARROW_LEFT', look: 'bare' })),
    h('p', { class: 'medium' }, `${writerOf(one.by, one.machine)}, ${when(one.at)}`),
    isNow ? h('p', { class: 'text' }, clean(one.text) || 'The text is empty.') : [
      note('What going back would change:'), diffView(nowOf(doc).text, one.text, 'What going back would change'),
      line(button('Go back to this', restore, { id: 'text-back', icon: 'ARROW_BEND_UP_LEFT', blocked: blocked() || (isUnsaved(doc) && 'Save or undo your own text first') }))]);
}
