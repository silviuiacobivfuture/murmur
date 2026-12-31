// The style of a late script: it is there before its parts are shown, and one that did not
// come is asked for again.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

const source = fs.readFileSync('page/shell.js', 'utf8');
const code = source.slice(source.indexOf('function loadStyle('), source.indexOf('function loadScript('));
const links = [];
const h = (tag, props) => {
  const heard = {};
  const link = { tag, ...props, heard, addEventListener: (name, act) => { heard[name] = act; }, remove: () => links.splice(links.indexOf(link), 1) };
  return link;
};
const document = { getElementById: (id) => links.find((link) => link.id === id) || null, head: { append: (link) => links.push(link) } };
const loadStyle = vm.runInNewContext(`${code}; loadStyle`, { document, h, pageVersion: () => '?v=1' });

assert.equal(loadStyle(null), null);
const lost = loadStyle('/machines.css');
assert.equal(links[0].href, '/machines.css?v=1');
links[0].heard.error();
await assert.rejects(lost, /machines\.css/);
assert.equal(links.length, 0);

const come = loadStyle('/machines.css');
links[0].heard.load();
await come;
assert.equal(loadStyle('/machines.css'), null);
assert.equal(links.length, 1);
