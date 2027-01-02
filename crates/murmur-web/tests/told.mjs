// What murmur's module in a Claude tells, with answers in the form of Claude Code 2.1.358.
import assert from 'node:assert/strict';
import { account, look } from '../../../plugin/murmur/hooks/told.js';

const denied = async () => { throw new Error('denied'); };
const claude = (session) => ({
  session: { version: async () => ({ version: '2.1.358', base: '2.1.358' }), identity: denied, ...session },
  state: { get: async ({ key }) => ({ servers: { value: [{ name: 'db', scope: 'local', state: 'connected' }] }, mode: { value: 'auto' } })[key] },
  tool: { list: async () => [{ name: 'mcp__db__read' }, { name: 'Bash' }] },
});

// The version is an object there, and a word in murmur.
assert.deepEqual(await look(claude()), { version: '2.1.358', mode: 'auto', servers: [{ name: 'db', scope: 'local', state: 'connected' }], plugins: [], tools: { db: ['read'] } });
assert.equal((await look(claude({ version: denied }))).version, '');

// Claude Code keeps the account from plugins. When Claude answered is known in any case.
assert.deepEqual(await account(claude(), 7), { account: { kind: '', answered: 7 } });
assert.deepEqual(await account(claude(), undefined), {});
const known = claude({ identity: async () => ({ kind: 'claude.ai', accountId: 'x' }) });
assert.deepEqual(await account(known, 7), { account: { kind: 'claude.ai', id: 'x', answered: 7 } });
