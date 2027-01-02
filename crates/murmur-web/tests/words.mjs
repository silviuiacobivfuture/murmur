// The window and the page say the same with the same words. Each text here stands in both,
// and the words that one of them had before stand in neither.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const PAIRS = [
  // The menu of a chat.
  'Open the chat', 'Its messages.', 'The messages to all of them.', 'See its work', 'Open its settings', 'Copy its address', 'As name@machine.',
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

// Without comments, with each text on one line and each value as X.
function read(folder, end) {
  const names = fs.readdirSync(folder, { recursive: true }).filter((one) => one.endsWith(end));
  const all = names.map((name) => fs.readFileSync(path.join(folder, name), 'utf8').replace(/^\s*\/\/.*$/gm, ''));
  return all.join('\n').replace(/\\\n\s*/g, '').replace(/\$?\{[^{}]*\}/g, 'X');
}

const page = read('page', '.js');
const window_ = '../murmur-window/src';
if (fs.existsSync(window_)) {
  const texts = read(window_, '.rs');
  for (const pair of PAIRS) {
    assert.ok(page.includes(pair), `the page does not say: ${pair}`);
    assert.ok(texts.includes(pair), `the window does not say: ${pair}`);
  }
  for (const old of NEITHER) assert.ok(!page.includes(old) && !texts.includes(old), `one of them still says: ${old}`);
  console.log(`${PAIRS.length} texts are the same in the window and on the page`);
}
