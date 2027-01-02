// One entry of an agent's work: text, thinking, a tool, or its result. It is loaded once
// somebody opens the work of one, as is all that `work-track.js` names.
//
// All texts are from a transcript, which anybody could have written. They are
// only ever shown as text.

// How many parts of one text the page loads. More would make it slow.
const MAX_PARTS = 8;

// What tools do, in plain words: the group they are counted in, what is done to
// one, and the field that says to which.
const DEEDS = {
  Read: ['read', 'Read', 'file_path', 'a file'],
  Write: ['change', 'Wrote', 'file_path', 'a file'],
  Edit: ['change', 'Changed', 'file_path', 'a file'],
  MultiEdit: ['change', 'Changed', 'file_path', 'a file'],
  NotebookEdit: ['change', 'Changed', 'notebook_path', 'a notebook'],
  Bash: ['run', 'Ran', 'command', 'a command'],
  PowerShell: ['run', 'Ran', 'command', 'a command'],
  Grep: ['search', 'Searched for', 'pattern', 'text'],
  Glob: ['search', 'Searched for files', 'pattern', ''],
  WebFetch: ['open', 'Opened', 'url', 'a web page'],
  WebSearch: ['web', 'Searched the web for', 'query', 'something'],
  TodoWrite: ['plan', 'Updated its list of tasks', '', ''],
  TaskCreate: ['plan', 'Added a task:', 'subject', ''],
  TaskUpdate: ['plan', 'Updated a task', '', ''],
  Skill: ['skill', 'Used the skill', 'skill', ''],
  AskUserQuestion: ['ask', 'Asked you a question', '', ''],
  Task: ['agent', 'Subagent', 'description', ''],
  Agent: ['agent', 'Subagent', 'description', ''],
};
const GLYPHS = {
  read: 'FILE', change: 'PENCIL_SIMPLE', run: 'TERMINAL_WINDOW', search: 'MAGNIFYING_GLASS', open: 'GLOBE', web: 'GLOBE',
  message: 'PAPER_PLANE_RIGHT', ask: 'HAND_PALM', plan: 'CHECK_SQUARE', agent: 'TREE_STRUCTURE',
};
const COUNTED = {
  read: (count) => `read ${plural(count, 'file', 'files')}`,
  change: (count) => `changed ${plural(count, 'file', 'files')}`,
  run: (count) => `ran ${plural(count, 'command', 'commands')}`,
  search: (count) => `searched ${plural(count, 'time', 'times')}`,
  open: (count) => `opened ${plural(count, 'web page', 'web pages')}`,
  web: (count) => `searched the web ${plural(count, 'time', 'times')}`,
  plan: () => 'updated its list of tasks',
  skill: (count) => `used ${plural(count, 'skill', 'skills')}`,
  ask: (count) => `asked you ${plural(count, 'question', 'questions')}`,
  message: (count) => `sent ${plural(count, 'message', 'messages')}`,
};

function deedOf(tool) {
  if (Object.hasOwn(DEEDS, tool.name)) return DEEDS[tool.name];
  if (/murmur.*__send$/.test(tool.name)) return ['message', 'Sent a message to', 'to', 'an agent'];
  if (/murmur.*__ask_human$/.test(tool.name)) return ['ask', 'Asked you a question', '', ''];
  return ['', `Used ${toolName(tool.name)}`, '', ''];
}

// Tools of a server are named `mcp__server__tool`.
function toolName(name) {
  const [, server, tool] = /^mcp__(.+?)__(.+)$/.exec(name) || [];
  return tool ? `${oneLine(tool, 60)} of ${oneLine(server, 60)}` : oneLine(name, 60) || 'a tool';
}

// The text of a tool has a line for each field.
function fieldOf(entry, name) {
  const start = `${name}:`;
  const lines = entry.text.split('\n');
  const place = lines.findIndex((text) => text.startsWith(start));
  if (place < 0) return '';
  return lines[place].slice(start.length).trim() || (lines[place + 1] || '').trim();
}

const isPictureEntry = (entry) => !entry.text && entry.size > 0 && ['text', 'result'].includes(entry.kind);

// Puts what belongs together into blocks: a text, a notice, a subagent, or steps
// that followed each other. A step is a use of a tool with its results.
function blocksOf(track) {
  if (track.built === track.version) return track.blocks;
  const blocks = [];
  const steps = new Map();
  let group = null;
  const add = (step) => {
    if (!group) {
      group = { kind: 'steps', steps: [] };
      blocks.push(group);
    }
    group.steps.push(step);
  };
  for (const entry of track.entries.values()) {
    const key = entryKey(entry);
    if (entry.kind === 'result') {
      const known = steps.get(entry.call);
      if (known) {
        known.results.push(entry);
        continue;
      }
    }
    if (['tool', 'result', 'thinking'].includes(entry.kind)) {
      const isFirst = entry.call && !steps.has(entry.call);
      const step = { key: isFirst ? `call ${entry.call}` : key, at: entry.at, tool: null, thought: null, results: [] };
      if (isFirst) steps.set(entry.call, step);
      if (entry.kind === 'tool') step.tool = entry;
      else if (entry.kind === 'thinking') step.thought = entry;
      else step.results.push(entry);
      const what = step.tool && (entry.subagent ? 'agent' : { agent: 'agent', message: 'sent' }[deedOf(entry)[0]]);
      if (what) {
        group = null;
        blocks.push({ kind: what, key: step.key, step });
      } else add(step);
    } else {
      group = null;
      blocks.push({ kind: entry.kind, key, entry });
    }
  }
  for (const block of blocks) if (block.steps) block.key = nameGroup(track, block.steps);
  return Object.assign(track, { built: track.version, blocks }).blocks;
}

// A group keeps its name when it grows at either end, so it stays open.
function nameGroup(track, steps) {
  const known = steps.map((step) => track.groups.get(step.key)).find(Boolean) || `group ${steps[0].key}`;
  for (const step of steps) track.groups.set(step.key, known);
  return known;
}

const hasFailed = (step) => step.results.some((entry) => entry.failed);
const isUnanswered = (step) => Boolean(step.tool) && !step.results.length;

// Such as "Read 4 files, ran 2 commands".
function summaryOfSteps(steps) {
  const counts = new Map();
  const others = [];
  for (const step of steps) {
    if (!step.tool) continue;
    const [what, , field] = deedOf(step.tool);
    if (!what) others.push(toolName(step.tool.name));
    else {
      if (!counts.has(what)) counts.set(what, new Set());
      // The same file twice is one file.
      const about = ['read', 'change'].includes(what) && fieldOf(step.tool, field);
      counts.get(what).add(about || step.key);
    }
  }
  const parts = [...counts].map(([what, all]) => COUNTED[what](all.size));
  if (others.length) {
    const isOne = new Set(others).size === 1;
    if (!isOne) parts.push(`used ${others.length} other tools`);
    else parts.push(`used ${others[0]}${others.length > 1 ? ` ${others.length} times` : ''}`);
  }
  const thoughts = steps.filter((step) => step.thought).length;
  if (!parts.length && thoughts) parts.push(`thought ${plural(thoughts, 'time', 'times')}`);
  const text = parts.join(', ') || plural(steps.length, 'earlier result', 'earlier results');
  return text[0].toUpperCase() + text.slice(1);
}

function titleOfStep({ tool, thought }) {
  if (thought) return 'Thinking';
  if (!tool) return 'Result of an earlier step';
  const [, deed, field, otherwise] = deedOf(tool);
  // Its start could be the secret.
  let about = field && !tool.sensitive ? oneLine(fieldOf(tool, field), 160) : '';
  // The end of a path says the most. All of it is in the input.
  if (field.endsWith('_path')) about = about.split('/').slice(-2).join('/');
  const change = !tool.sensitive && changeOf(tool);
  return `${deed} ${about || otherwise}`.trim() + (change ? changeWords(change) : '');
}

// What kind of step it is, seen without reading.
const glyphOfStep = ({ tool, thought }) => (thought ? 'CHAT_TEXT' : (tool && GLYPHS[deedOf(tool)[0]]) || 'WRENCH');

// What the Human has to do before this step goes on.
function waitsFor({ track }, step, runs) {
  if (!runs || !isUnanswered(step) || track.id || !openDialogs().some((item) => dialogFrom(item) === workedBy(track.of))) return null;
  return deedOf(step.tool)[0] === 'ask' ? 'Waits for your answer' : 'Waits for your yes';
}

// A line that opens what is below it. `at` is a path of keys, since a transcript
// could name itself as its own subagent.
function fold({ track: { of } }, at, look, body) {
  const open = of.opened.has(at);
  const { glyph, tone, title, about, failed, waiting, asks, done, time, kind = '' } = look;
  return h('div', { key: at, class: `fold ${kind} ${open ? 'open' : ''}`, 'data-message': '' },
    h('button', { type: 'button', class: 'fold-line', 'aria-expanded': String(open), onclick: () => toggleWork(at, of) },
      h('span', { class: 'caret' }), icon(glyph, 16, asks ? 'warn' : failed && !waiting ? 'bad' : tone),
      h('span', { class: 'cut grow' }, title, about && h('span', { class: 'faint' }, ` ${about}`)),
      failed > 0 && h('span', { class: 'small medium bad' }, failed === true ? 'Failed' : `${failed} failed`),
      asks ? h('span', { class: 'small medium warn' }, asks) : waiting ? h('span', { class: 'small medium accent' }, 'Running')
        : done && !failed && h('span', { class: 'done' }, icon('CHECK', 14), h('span', { class: 'hidden' }, 'Done')),
      time && h('span', { class: 'faint', 'data-tip': exact(time) }, when(time))),
    open && h('div', { key: 'body', class: 'fold-body' }, body()));
}

function stepsView(place, { key, steps }, runs) {
  if (steps.length === 1) return stepView(place, steps[0], runs);
  const failed = steps.filter(hasFailed).length;
  return fold(place, `${place.at}/${key}`, {
    glyph: new Set(steps.map(glyphOfStep)).size === 1 ? glyphOfStep(steps[0]) : 'WRENCH', tone: 'tool', title: summaryOfSteps(steps), failed,
    waiting: runs && isUnanswered(steps.at(-1)), asks: waitsFor(place, steps.at(-1), runs), done: !isUnanswered(steps.at(-1)), time: steps.at(-1).at,
  }, () => steps.map((step) => stepView(place, step, runs && step === steps.at(-1))));
}

function stepView(place, step, runs) {
  const { tool, thought, results } = step;
  const asks = waitsFor(place, step, runs);
  const isShown = tool && (!tool.sensitive || place.track.of.opened.has(`secret ${entryKey(tool)}`));
  return fold(place, `${place.at}/${step.key}`, {
    glyph: glyphOfStep(step), tone: 'tool', title: titleOfStep(step), asks, done: tool && results.length > 0,
    failed: hasFailed(step), waiting: runs && isUnanswered(step), time: step.at, kind: thought ? 'thought' : '',
  }, () => (thought ? entryText(place, thought) : [
    isShown && changeOf(tool) && [partName('What changed'), changeView(changeOf(tool))],
    tool && [partName(`Input for ${toolName(tool.name)}`), entryText(place, tool)],
    partName(hasFailed(step) ? 'Result: failed' : 'Result', hasFailed(step) ? 'bad' : 'soft'),
    results.map((entry) => entryText(place, entry)),
    !results.length && note(asks ? 'It goes on once you have answered.' : runs ? 'It is still running.' : 'No result was kept.'),
  ]));
}

// A message to another agent, with all of its words below the line.
function sentView(place, { step }, runs) {
  const words = !step.tool.sensitive && sentWords(step.tool);
  return h('div', { key: `${place.at}/${step.key}`, class: 'sent lines' }, stepView(place, step, runs),
    words && h('div', { key: 'words', class: `between-box ${lookOf(workedBy(place.track.of) || 'agent@').paint}` }, plainEntry(words)));
}

const partName = (text, tone = 'soft') => h('h3', { key: text, class: `small medium ${tone}` }, text);

// The text of an entry, with what is needed to see all of it.
// Written as in a conversation: code, lists and headings, without their marks.
function plainEntry(text) {
  if (layout.ink) return h('p', { class: 'text' }, layout.ink(text));
  if (chat.made) return h('div', { class: 'said-text' }, chat.made.paintText(clean(text)));
  if (!chat.loading && !chat.failure) loadScript(chat);
  return h('p', { class: 'text' }, text);
}

function entryText(place, entry) {
  const key = entryKey(entry);
  const { track } = place;
  if (isPictureEntry(entry)) {
    return h('div', { key, class: 'line' }, icon('FILE'), note(`${oneLine(entry.name, 60) || 'Picture'}, ${size(entry.size)}. It is not shown here.`));
  }
  if (entry.sensitive && !track.of.opened.has(`secret ${key}`)) {
    return h('div', { key, class: 'line secret' }, icon('LOCK', 16, 'warn'),
      h('span', { class: 'note grow' }, 'Hidden, because something in it looks like a password or token.'),
      button('Show', () => toggleWork(`secret ${key}`, track.of), { small: true, tip: 'murmur cannot recognise every secret. Others may be visible.' }));
  }
  if (!entry.text.trim()) return h('p', { key, class: 'note' }, 'Nothing.');
  const isPlain = ['text', 'thinking', 'notice'].includes(entry.kind);
  const loaded = (entry.parts || 0) >= MAX_PARTS;
  return h('div', { key, class: 'entry-text' },
    isPlain ? plainEntry(entry.text) : h('pre', { class: 'well', tabindex: 0 }, entry.text),
    entry.broken && note(`The rest was not loaded: ${entry.broken}`),
    entry.is_cut && (loaded ? note(`It has ${size(entry.size)}, which is too long for this page.`)
      : button(entry.busy ? 'Loading' : `Show more of ${size(entry.size)}`, () => loadBlock(track, entry), {
        small: true, blocked: blocked() || (entry.busy ? 'It is being loaded' : null),
      })));
}

// Who an entry is from: the kind, the name, more about it, and the look.
function speakerOf(place, entry) {
  if (entry.actor === 'human') return ['human', 'You', null, lookOf(null)];
  if (entry.actor === 'agent') return ['agent', place.name, null, lookOf(workedBy(place.track.of) || 'agent@')];
  const from = oneLine(entry.name, 130);
  // As murmur names another Human to Claude.
  const [person, isPerson] = from.split(', who is not your Human');
  if (isPerson !== undefined) return ['guest', person, null, lookOf(null, person)];
  const machine = machines().find((other) => other.name === address(from).machine);
  const human = machine && otherOf(machine);
  return [human ? 'guest' : 'peer', from.includes('@') ? titleOf(from) : from || 'Another agent', from.includes('@') && `${from}${ofHuman(human)}`, lookOf(from.includes('@') ? from : 'agent@', human)];
}

function textView(place, { key, entry }, isTask) {
  const [actor, name, about, look] = isTask ? ['agent', 'Its task', null, lookOf(workedBy(place.track.of) || 'agent@')] : speakerOf(place, entry);
  const isOther = ['peer', 'guest'].includes(actor);
  return h('article', { key: `${place.at}/${key}`, class: `message ${actor === 'human' ? 'mine' : ''} ${isOther ? `between-box ${look.paint}` : ''}`, 'data-message': '', 'data-item': '', tabindex: -1 },
    !isOther && h('span', { class: `bar ${actor}` }),
    isOther && badge('ARROWS_LEFT_RIGHT', 'From another agent', 'plain'),
    h('div', { class: `line said-by ${look.paint}` }, whoIcon(look),
      grow(h('h2', { class: 'cut strong who-name' }, name), about && faint(about), place.track.of.inChat && actor === 'human' && faint('in the terminal')),
      entry.at && h('span', { class: 'faint', 'data-tip': exact(entry.at) }, when(entry.at))),
    entryText(place, entry));
}

// What Claude Code itself says. An error is open, all else is one line.
function noticeView(place, { key, entry }) {
  const at = `${place.at}/${key}`;
  if (entry.failed) {
    return h('div', { key: at, class: 'failed-notice', 'data-message': '' },
      h('div', { class: 'line' }, icon('WARNING_CIRCLE', 16, 'bad'), h('span', { class: 'strong bad' }, 'Claude Code failed')),
      entryText(place, entry));
  }
  return fold(place, at, {
    glyph: 'TEXT_T', tone: 'plain', title: 'Note of Claude Code', time: entry.at,
    about: entry.sensitive ? '' : oneLine(entry.text, 120),
  }, () => entryText(place, entry));
}

const subagentOf = ({ tool, results }) => tool.subagent || (results.find((entry) => entry.subagent) || {}).subagent || null;

function subagentView(place, { step }, runs) {
  const { tool, results } = step;
  const at = `${place.at}/${step.key}`;
  const id = subagentOf(step);
  const kind = oneLine(fieldOf(tool, 'subagent_type'), 40);
  const name = `Subagent${kind ? ` ${kind}` : ''}`;
  return fold(place, at, {
    glyph: 'TREE_STRUCTURE', tone: 'agent', kind: 'subagent', failed: hasFailed(step),
    title: h('span', { class: 'medium' }, name), about: tool.sensitive ? '' : oneLine(fieldOf(tool, 'description'), 160),
    waiting: runs && isUnanswered(step), done: !isUnanswered(step), time: step.at,
  }, () => {
    const track = id && trackOf(id, place.track.of);
    const isMissing = !track || track.missing;
    return [
      isMissing && [
        h('div', { key: 'missing', class: 'line' }, h('span', { class: 'note grow' }, 'Its steps were not found.'),
          button('Look again', () => lookAgain(place.track, step), { small: true, blocked: blocked() })),
        partName('Its task'), entryText(place, tool),
      ],
      !isMissing && trackView({ at, track, name: kind || 'Subagent' }, isUnanswered(step)),
      results.length > 0 && [partName(hasFailed(step) ? 'Its answer: failed' : 'Its answer', hasFailed(step) ? 'bad' : 'soft'),
        fold(place, `${at}/answer`, { glyph: 'ARROW_BEND_UP_LEFT', tone: 'agent', title: 'What the agent got back' },
          () => results.map((entry) => entryText(place, entry)))],
    ];
  });
}

// A block is only drawn again if it changed. One that is open can change inside, so
// it is always drawn.
function blockPart(place, block, isLast, runs) {
  const { track } = place;
  const { key, entry, step, steps = step ? [step] : [] } = block;
  // A single step has no group around it.
  const at = `${place.at}/${block.kind === 'steps' && steps.length === 1 ? steps[0].key : key}`;
  const make = () => blockView(place, block, isLast, runs);
  const { opened, inChat } = track.of;
  if ((track.of !== work && !inChat) || opened.has(at)) return make();
  const time = entry ? entry.at : steps.at(-1).at;
  const sign = ['block', at, place.name, namesNow(), blocked(), Boolean(chat.made), runs && isLast, runs && Boolean(step), runs && steps.length > 0 && waitsFor(place, steps.at(-1), true), time && when(time), steps.length, steps.filter(hasFailed).length,
    steps.length > 0 && isUnanswered(steps.at(-1)), !track.older && track.blocks[0] === block,
    entry && [entry.text.length, entry.busy, entry.broken, entry.parts, opened.has(`secret ${entryKey(entry)}`)], block.kind === 'sent' && [step.tool.text.length, opened.has(step.key)]].join('|');
  return part(block.kind === 'text' ? 'article' : 'div', at, sign, make);
}

// `isTask` is for the first text of a subagent, which its agent wrote.
function blockView(place, block, isLast, runs) {
  if (block.kind === 'steps') return stepsView(place, block, runs && isLast);
  // Several subagents work at the same time.
  if (block.kind === 'agent') return subagentView(place, block, runs);
  if (block.kind === 'sent') return sentView(place, block, runs && isLast);
  if (block.kind === 'notice') return noticeView(place, block);
  const { track } = place;
  return textView(place, block, track.id && !track.older && track.blocks[0] === block && block.entry.actor === 'agent');
}
