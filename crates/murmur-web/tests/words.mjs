// The window and the page say the same with the same words. Each text here stands in both,
// and the words that one of them had before stand in neither.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const PAIRS = [
  // The menu of a chat.
  'Open the chat', 'Its messages.', 'The messages to all of them.', 'See its work', 'See its messages with others', 'Only its owner sees its work.', 'Open its settings', 'Copy its address', 'As name@machine.',
  'As you write it to an agent.', 'Move to a room', 'Hide chat', 'Remove from the room', 'It opens on its machine.',
  // A machine that leaves.
  'It can join again with your murmur password.', 'It can join again with an invitation.',
  // The end of an access, for a person and for an agent that was lent.
  'End access now', 'It counts at once:', 'Work that an agent began goes on. To stop it, stop the agent', 'What was read or sent cannot be taken back',
  'To have it again, ask for it again', 'Ask the owner',
  // What is proposed.
  'Join it with a task that is there',
  // The help.
  'What the colours mean', 'Each agent has one colour, the same on all screens.', 'The sign says whose it is.',
  'Green, amber and red only say how something is going.',
  // The layout of herdr.
  'goto', 'find anything, or do it', 'keybinds', 'hide sidebar', 'exit: back to murmur', 'Swap with focused pane', 'Open its page', 'More for this agent',
];
const NEITHER = ['It opens on X.', 'Ask the owner first', 'The machine can join again with your murmur password'];

// What the guide says too, when it tells where to press.
const GUIDE = [
  'Open the chat', 'Move to a room', 'Hide chat', 'Remove from the room', 'Start again', 'What the colours mean', 'Open it here',
  'Show a terminal window for new agents', 'Green, amber and red only say how something is going.',
];
// The words for the same thing in all four places: the command line has them as well.
const EVERYWHERE = [
  'Take back', 'Full access', 'Rename', 'To do', 'In work', 'Review', 'Allow', 'Deny', 'Finish', 'Accept', 'Put back', 'Inbox', 'Subagents',
  'Hotkeys', 'Clipboard', 'Usage', 'Limits',
];

// Without comments, with each text on one line and each value as X.
function read(folder, end) {
  const names = fs.readdirSync(folder, { recursive: true }).filter((one) => one.endsWith(end));
  const all = names.map((name) => fs.readFileSync(path.join(folder, name), 'utf8').replace(/^\s*\/\/.*$/gm, ''));
  return all.join('\n').replace(/\\\n\s*/g, '').replace(/\$\{[^{}\n]*\}|\{[\w.:#?]*\}/g, 'X');
}

const page = read('page', '.js');
const window_ = '../murmur-window/src';
const says = (texts, where, all) => all.forEach((one) => assert.ok(texts.includes(one), `${where} does not say: ${one}`));
if (fs.existsSync(window_)) {
  // What all places share comes from one file.
  const texts = ['', '/flow', '/start_windows'].map((part) => (part ? fs.readFileSync(`../murmur-proto/src${part}.rs`, 'utf8') : read(window_, '.rs'))).join('\n');
  const inGuide = read('../../docs/guide', '.md').replace(/\*\*|`/g, '').replace(/\s+/g, ' ');
  const command = read('../murmur-cli/src', '.rs');
  for (const [where, all] of [['the page', page], ['the window', texts]]) says(all, where, [...PAIRS, ...GUIDE, ...EVERYWHERE]);
  says(inGuide, 'the guide', [...GUIDE, ...EVERYWHERE]);
  says(command, 'the command line', EVERYWHERE);
  for (const old of NEITHER) {
    for (const all of [page, texts, inGuide, command]) assert.ok(!all.includes(old), `one of them still says: ${old}`);
  }

  // The keys of herdr: the same ones with the same words, and those of the guide are among them.
  const keysOf = (file, pattern) => [...fs.readFileSync(file, 'utf8').matchAll(pattern)].map(([, pressed, name]) => `${pressed}: ${name}`).sort();
  const onPage = keysOf('page/herdr/keys.js', /^ {2}\['[^']+', '([^']+)', '([^']+)',/gm);
  const inWindow = keysOf(`${window_}/herdr/commands.rs`, /\bkey\(\s*[A-Z]+,\s*"([^"]+)",\s*"([^"]+)",/g);
  assert.ok(onPage.length > 25);
  assert.deepEqual(inWindow, onPage);
  const part = fs.readFileSync('../../docs/guide/screens.md', 'utf8').split('## Several agents side by side')[1].split('\n## ')[0];
  const told = [...part.matchAll(/^\| (`.+?`) \|/gm)].flatMap(([, keys]) => [...keys.matchAll(/`([^`]+)`/g)].map(([, one]) => one));
  assert.ok(told.length > 5);
  for (const one of told) assert.ok(onPage.some((key) => key.startsWith(`${one}: `)), `herdr has no key ${one}`);
}
