// The signatures of a phone. `src/signature_tests.rs` checks the same example, so
// both sides agree about every byte.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import { webcrypto } from 'node:crypto';

const source = fs.readFileSync('page/app/signing.js', 'utf8');
const { signer, statement } = await import(`data:text/javascript,${encodeURIComponent(source)}`);
const { subtle } = webcrypto;
const SIGNING = { name: 'ECDSA', hash: 'SHA-256' };
const example = JSON.parse(fs.readFileSync('tests/signed.json', 'utf8'));
const unbase64 = (text) => Buffer.from(text, 'base64url');

const importKey = (raw) => subtle.importKey('raw', raw, { name: 'ECDSA', namedCurve: 'P-256' }, true, ['verify']);
async function verify(key, method, target, said) {
  const [time, nonce, once, body, signature] = said.split('.');
  const text = statement({ method, target, time, nonce, once, body });
  return subtle.verify(SIGNING, key, unbase64(signature), new TextEncoder().encode(text));
}

{
  const key = await importKey(unbase64(example.key));
  assert(await verify(key, example.method, example.target, example.signed), 'the example is good');
  assert(!await verify(key, example.method, `${example.target}1`, example.signed));
  console.log('ok: the example of both sides');
}

// A server with its own clock and nonces, and a browser that forgets nothing.
let kept = null;
let clock = 1_800_000_000_000;
const AHEAD = 3_600_000;
const server = { nonce: 'a'.repeat(32), asked: [], refuse: 0, nonces: 0 };
const store = { load: async () => kept, save: async (pair) => { kept = pair; } };
const reply = (status, value) => new Response(JSON.stringify(value), { status });
const fetch = async (target, options) => {
  if (target === '/api/nonce') {
    server.nonces += 1;
    return reply(200, { nonce: server.nonce, time: clock + AHEAD, lasts: 600_000 });
  }
  server.asked.push({ target, ...options });
  if (server.refuse > 0) {
    server.refuse -= 1;
    return reply(403, { code: 'web.unsigned' });
  }
  return reply(200, {});
};
const phone = () => signer({ store, crypto: webcrypto, fetch, now: () => clock });
const first = phone();
const last = () => server.asked.at(-1);
const signed = () => last().headers['x-murmur-signed'];

{
  await Promise.all([first.register(), first.address('/api/events')]);
  assert.equal(kept.privateKey.extractable, false, 'nobody can read the key');
  await assert.rejects(subtle.exportKey('pkcs8', kept.privateKey));
  const { key } = JSON.parse(last().body);
  assert.equal(unbase64(key).length, 65);
  assert(await verify(await importKey(unbase64(key)), 'POST', '/api/key', signed()), 'it shows that it has the key');
  const hash = Buffer.from(await subtle.digest('SHA-256', Buffer.from(last().body))).toString('hex');
  assert.equal(signed().split('.')[3], hash);
  assert.equal(signed().split('.')[0], String(clock + AHEAD), 'the time is that of the server');
  console.log('ok: a phone registers a key that nobody can read');
}

{
  await first.ask('/api/send', { method: 'POST', body: '{"text":"é"}' });
  const before = signed();
  await first.ask('/api/send', { method: 'POST', body: '{"text":"é"}' });
  assert.notEqual(signed(), before, 'each works once');
  await phone().ask('/api/lock', { method: 'POST', body: '{}' });
  assert(await verify(kept.publicKey, 'POST', '/api/lock', signed()), 'after a reload it is the same key');
  const plain = await first.address('/api/events');
  assert.match(plain, /^\/api\/events\?signed=[\w.-]+$/);
  const more = await first.address('/api/history?before=5');
  const [target, said] = more.split('&signed=');
  assert(await verify(kept.publicKey, 'GET', target, said));
  console.log('ok: requests and addresses are signed');
}

{
  const count = () => [server.asked.length, server.nonces];
  let [asked, nonces] = count();
  // The server restarted.
  server.nonce = 'b'.repeat(32);
  server.refuse = 1;
  assert.equal((await first.ask('/api/status')).status, 200);
  assert.deepEqual(count(), [asked + 2, nonces + 1]);
  assert.equal(signed().split('.')[1], server.nonce);
  // It does not try for ever.
  [asked, nonces] = count();
  server.refuse = 9;
  assert.equal((await first.ask('/api/status')).status, 403);
  assert.deepEqual(count(), [asked + 2, nonces + 1]);
  server.refuse = 0;
  clock += 600_000;
  [asked, nonces] = count();
  await Promise.all([first.ask('/api/status'), first.ask('/api/storage')]);
  assert.equal(server.nonces, nonces + 1, 'one new nonce is enough');
  console.log('ok: a nonce is replaced when it is too old or unknown');
}
