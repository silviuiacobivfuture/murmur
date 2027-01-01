// Agents of one name on two machines: wherever one of them is named, the page
// says on which machine it is, in all its views.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

class Node {
  constructor(data) { Object.assign(this, { data, kids: [], attributes: {}, style: { setProperty() {} } }); }
  append(...kids) { this.kids.push(...kids); }
  setAttribute(name, value) { this.attributes[name] = value; }
  addEventListener() {}
  getBoundingClientRect() { return { top: 0 }; }
  querySelectorAll() { return []; }
  cloneNode() { return this; }
  remove() {}
  get text() { return this.data ?? this.kids.map((kid) => kid.text).join(''); }
  get names() { return [this.attributes['aria-label'], ...this.kids.flatMap((kid) => kid.names)].filter(Boolean); }
}
const storage = () => ({ getItem: () => null, setItem() {}, removeItem() {} });
const context = vm.createContext({
  draw() {},
  Node, URL, console, AbortSignal: {}, setInterval() {}, setTimeout() {}, clearTimeout() {},
  document: {
    hidden: false, createElement: () => new Node(), createElementNS: () => new Node(), createTextNode: (data) => new Node(data),
    getElementById: () => new Node(), addEventListener() {},
    documentElement: { dataset: {}, style: { setProperty() {} } }, body: new Node(), querySelector: () => ({}),
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }),
  addEventListener() {}, requestAnimationFrame() {}, EventSource: class { close() {} },
  navigator: { platform: 'Linux', userAgent: '' }, location: { hash: '', pathname: '/', href: 'https://desk.example/' },
  history: { state: null, pushState() {}, replaceState() {} }, sessionStorage: storage(), localStorage: storage(), innerWidth: 1280,
});
context.window = context;
const filesOf = (file) => [...fs.readFileSync(file, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => path);
const listed = filesOf('src/assets.rs');
listed.splice(-1, 0, ...filesOf('src/inbox.rs'));
vm.runInContext(listed.slice(0, -1).map((path) => fs.readFileSync(path, 'utf8')).join('\n'), context);
const run = (code) => vm.runInContext(code, context);
// The screens that are loaded later, as the module they are.
for (const file of ['more', 'inside', 'machines', 'chat', 'agents']) run(`(() => { ${[...fs.readFileSync(`src/${file}.rs`, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => fs.readFileSync(path, 'utf8')).join('\n')} })()`);
const draw = (code) => run(`h('div', null, ${code})`);

const policy = { policy: 'ask', source: 'default' };
const agent = (name, title) => ({ name, title, status: 'working', policy, folder: `~/code/${name}`, activity: 'Reads', since: 0 });
const machine = (id, name, agents) => ({ id: [id], name, is_this: id === 1, online: true, agents, queued: 0, facts: null });
const event = (author, sequence, name, what) => ({ id: { author: [author], sequence }, machine: name, timestamp: { millis: sequence, counter: 0 }, event: what, state: 'delivered' });
const status = (machines) => ({
  room: 'home', machines, rooms: [], settings: { agents: [{ agent: { agent: 'api', machine: 'desk' }, roles: [], project: null, counts: true }, { agent: { agent: 'api', machine: 'laptop' }, roles: [], project: null, counts: false }], projects: [], lacks: [], approval: 'ask' }, approvals: [], questions: [], dialogs: [], role_requests: [],
  transfers: [], humans: [], problems: [], phones: [], devices: [], visits: [], invitations: [], roles: { order: [], leading: { state: 'here' } },
});
const both = [machine(1, 'desk', [agent('api', 'API'), agent('web', 'Website')]), machine(2, 'laptop', [agent('api', 'API'), agent('lint', '')])];
const show = (machines) => {
  context.status = status(machines);
  run("state.status = status; state.connection = 'open'");
};

// The machine alone tells most agents apart. A name that is there twice needs all.
show(both);
assert.equal(run("nameIn('web@desk')"), 'Website on desk');
assert.equal(run("nameIn('lint@laptop')"), 'lint on laptop');
assert.equal(run("nameIn('api@desk')"), 'API (api@desk)');
assert.equal(draw("agentName('web@desk')").text, 'Websitedesk');
assert.equal(draw("agentName('api@laptop')").text, 'APIapi@laptop');
assert.equal(run("nameIn('@all')"), '@all');
// Without a title the name is not there twice.
both[1].agents[0].title = '';
assert.equal(run("nameIn('api@laptop')"), 'api@laptop');
assert.equal(draw("agentName('api@laptop')").text, 'api@laptop');
assert.equal(draw("agentName('api@laptop', { after: 'asks you' })").text, 'api@laptopasks you');
// A long title is cut inside a sentence, so that the machine still fits.
both[0].agents[1].title = 'A title that is far too long to be written out in any sentence of the page';
assert.match(run("nameIn('web@desk')"), /^.{23,24}… on desk$/u);
both[0].agents[1].title = 'Website';

// Every view that names them.
const message = event(2, 7, 'laptop', { message: { from: { agent: 'api' }, to: { agent: 'web', machine: 'desk' }, machine: [1], team: null, text: 'Hello', attachments: [], hops: 0 } });
const question = event(2, 8, 'laptop', { question: { from: 'api', text: 'Which?', why: '', options: [] } });
Object.assign(context, { message, question });
run('state.status.approvals = [message]; state.status.questions = [question]');
const says = (code, ...parts) => {
  const view = draw(code);
  const all = [view.text, ...view.names].join('\n');
  for (const part of parts) assert.ok(all.includes(part), `${part} in ${code}: ${all}`);
};
says('homeView()', 'api@laptop', 'Websiteweb@desk', 'to message Website on desk');
says('waitingCard(blocking()[0])', 'api@laptop');
says("composer('api@laptop')", 'Write to api@laptop');
says("conversation('api@laptop')", 'api@laptop');
says('roomScript.made.roomPage()', 'api@desk', 'api@laptop', 'Include api@laptop');
says("roomScript.made.aboutView('api@laptop')", 'Roles of api@laptop');
says('navigation()', 'Served by desk');

// One machine has nothing to tell apart.
show([both[0]]);
assert.equal(run("nameIn('web@desk')"), 'Website');
assert.equal(draw("agentName('web@desk')").text, 'Website');
