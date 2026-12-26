// Loads the page's scripts as the server joins them, and checks whom the page
// offers to write to. Only what these views need of a browser is imitated.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

class Node {
  constructor(data) {
    Object.assign(this, { data, kids: [], attributes: {}, style: { setProperty() {} } });
  }
  append(...kids) { this.kids.push(...kids); }
  setAttribute(name, value) { this.attributes[name] = value; }
  addEventListener() {}
  get text() { return this.data ?? [this.attributes['aria-label'], ...this.kids.map((kid) => kid.text)].join(' '); }
}

const context = vm.createContext({
  Node, URL, console, setInterval() {}, setTimeout, clearTimeout,
  document: {
    createElement: () => new Node(), createElementNS: () => new Node(), createTextNode: (data) => new Node(data),
    getElementById: () => new Node(), addEventListener() {},
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }),
  addEventListener() {},
  navigator: { platform: 'Linux', userAgent: '' },
  location: { hash: '', href: 'https://desk.example/' },
});
context.window = context;

const listed = [...fs.readFileSync('src/assets.rs', 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => path);
// The last one starts the page, which needs a whole browser.
assert.equal(listed.pop(), 'page/start.js');
vm.runInContext(listed.map((path) => fs.readFileSync(path, 'utf8')).join('\n'), context);
const run = (code) => vm.runInContext(code, context);
const textOf = (code) => run(`h('div', null, ${code})`).text;

const show = (machines, teams) => {
  context.given = { machines, teams };
  run("Object.assign(state, { connection: 'online', status: given })");
};
const machine = (name, agents = []) => ({
  id: [...name].map((letter) => letter.charCodeAt(0)), name, online: true, is_this: name === 'desk',
  agents: agents.map((agent) => ({ name: agent, title: '', status: 'idle', policy: { policy: 'ask', source: 'default' } })),
});
const offered = (purpose, query) => {
  context.query = query;
  return JSON.parse(run(`JSON.stringify(find({ ...finder('${purpose}'), query }))`)).map(({ to }) => to);
};
const explains = (text) => {
  for (const part of ['1. Open a terminal and run `claude`.', '2. Type /murmur in it.', 'It then appears here.',
    'run `murmur plugin install` on that machine first', 'Copy /murmur']) assert.ok(text.includes(part), `${part} in ${text}`);
};

// Without agents, both lists say how one joins.
show([machine('desk'), machine('studio')], []);
for (const view of ["finderView(finder('write'))", 'conversationList()']) {
  const text = textOf(view);
  assert.ok(text.includes('No agent has joined yet'), text);
  explains(text);
}
assert.ok(run('joiningHint(machines()[1])').includes('No agent has joined yet. Open a terminal on that machine'));

// The name of a machine is never taken for a team.
for (const typed of ['@studio', 'studio', 'STU']) {
  assert.deepEqual(offered('write', typed), []);
  const text = textOf('finderView({ ...finder("write"), query })');
  assert.ok(text.includes('No agent has joined on studio'), text);
  explains(text);
}

// It is named too when other machines have agents.
show([machine('desk', ['docs']), machine('studio')], [{ name: 'crew', members: [] }, { name: 'docs', members: ['docs@desk'] }]);
run("talk.filter = '@studio'");
assert.ok(textOf('conversationList()').includes('No agent has joined on studio'));
run("talk.filter = ''");

// An unknown team is not offered, but an agent can be written to by address.
assert.deepEqual(offered('write', '@nobody'), []);
assert.ok(textOf('finderView({ ...finder("write"), query })').includes('No agent or team has this name.'));
assert.deepEqual(offered('write', 'later@studio'), ['later@studio']);

// Nothing can be sent to a team without agents.
assert.deepEqual(offered('write', '@crew'), ['@crew']);
const whyNot = (to) => run(`whyNotSend('${to}', { ...draftFor('${to}'), text: 'Hello' })`);
assert.equal(whyNot('@crew'), 'No agent is in this team yet');
assert.equal(whyNot('@gone'), 'This team does not exist any more');
assert.equal(whyNot('@docs'), null);
assert.equal(whyNot('docs@desk'), null);
run('log.loaded = true; log.complete = true');
assert.ok(textOf("noMessages('@crew')").includes('You can write to it once an agent is in this team'));
assert.ok(textOf("composerNote('@crew')").includes('No agent is in this team yet'));

// An interrupted paste says what it is about, and can only continue if the rest is there.
const paste = (state) => {
  context.paste = { from: 'studio', names: ['photos/', 'a.pdf'], done: 25, total: 100, started: 0, state, is_old: true };
  return run('state.status.paste = paste; pasteCard()').text;
};
assert.ok(paste('ready').includes('The paste from studio was interrupted'));
assert.ok(paste('ready').includes('photos/, a.pdf'));
assert.ok(paste('ready').includes('the clipboard of desk. You copied something else since.'));
assert.ok(paste('waiting').includes('studio is not online'));
assert.ok(!paste('running').includes('Continue'));
