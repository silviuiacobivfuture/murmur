// The key of this phone, and requests signed with it. The other side is
// src/signature.rs, and docs/ARCHITECTURE.md explains the scheme.
//
// No script can read the key, not even this one: the browser makes it, keeps it and
// signs with it. Nothing loads this file yet, see "The phone app" there.

const VERSION = 'murmur-phone-v1';
const HEADER = 'x-murmur-signed';
const ALGORITHM = { name: 'ECDSA', namedCurve: 'P-256' };
const SIGNING = { name: 'ECDSA', hash: 'SHA-256' };
const KEY = 'key';

const hex = (bytes) => Array.from(new Uint8Array(bytes), (byte) => byte.toString(16).padStart(2, '0')).join('');
const base64url = (bytes) => btoa(String.fromCharCode(...new Uint8Array(bytes)))
  .replaceAll('+', '-').replaceAll('/', '_').replaceAll('=', '');

// What the phone signs. All parts are text without line breaks.
export const statement = ({ method, target, time, nonce, once, body }) => (
  [VERSION, method, target, time, nonce, once, body].join('\n'));

// Keeps the key in this browser, for this address only.
export function browserStore(name = 'murmur') {
  const settled = (request) => new Promise((ok, failed) => {
    request.onsuccess = () => ok(request.result);
    request.onerror = () => failed(request.error);
  });
  const table = async (mode) => {
    const opening = indexedDB.open(name, 1);
    opening.onupgradeneeded = () => opening.result.createObjectStore('keys');
    const database = await settled(opening);
    return database.transaction('keys', mode).objectStore('keys');
  };
  return {
    load: async () => settled((await table('readonly')).get(KEY)),
    save: async (pair) => settled((await table('readwrite')).put(pair, KEY)),
  };
}

// `store` keeps a pair of keys. The rest is that of the browser, except in tests.
export function signer({ store, crypto = globalThis.crypto, fetch = (...all) => globalThis.fetch(...all), now = () => Date.now() }) {
  const { subtle } = crypto;
  let making = null;
  let latest = null;

  // One key, even if several requests need it at once.
  const keys = () => {
    making ??= (async () => {
      const kept = await store.load();
      if (kept) return kept;
      const made = await subtle.generateKey(ALGORITHM, false, ['sign', 'verify']);
      await store.save(made);
      return made;
    })().catch((error) => { making = null; throw error; });
    return making;
  };

  // The nonce of the server and its time, since the clock of a phone may be wrong.
  const renew = async () => {
    const answer = await fetch('/api/nonce', { cache: 'no-store' });
    if (!answer.ok) throw new Error(`no nonce: ${answer.status}`);
    const { nonce, time, lasts } = await answer.json();
    return { nonce, ahead: time - now(), until: now() + lasts };
  };
  const current = async () => {
    const before = latest;
    const known = await before?.catch(() => null);
    // Another request may have asked for a new one meanwhile.
    if ((!known || now() >= known.until) && latest === before) latest = renew();
    return latest;
  };

  // `target` is the path and query, `body` bytes or text. Each result works once.
  async function sign(method, target, body = '') {
    const bytes = typeof body === 'string' ? new TextEncoder().encode(body) : body;
    const [{ privateKey }, { nonce, ahead }, hash] = await Promise.all([keys(), current(), subtle.digest('SHA-256', bytes)]);
    const said = {
      method, target, nonce, time: String(Math.round(now() + ahead)), once: hex(crypto.getRandomValues(new Uint8Array(16))), body: hex(hash),
    };
    const signature = await subtle.sign(SIGNING, privateKey, new TextEncoder().encode(statement(said)));
    return [said.time, said.nonce, said.once, said.body, base64url(signature)].join('.');
  }

  // Asks as `fetch` does. After a restart of the server its old nonce is of no use,
  // so a request that was refused for its signature is signed once more.
  async function ask(target, { method = 'GET', headers = {}, body, ...others } = {}) {
    const once = async () => fetch(target, {
      ...others, method, body, headers: { ...headers, [HEADER]: await sign(method, target, body) },
    });
    const answer = await once();
    if (answer.status !== 403) return answer;
    const failure = await answer.clone().json().catch(() => null);
    if (failure?.code !== 'web.unsigned') return answer;
    latest = null;
    return once();
  }

  return {
    ask,
    // For live updates, pictures and downloads, which the browser asks for by itself.
    // It works once and only for a minute, so make it just before it is used.
    address: async (target) => `${target}${target.includes('?') ? '&' : '?'}signed=${await sign('GET', target)}`,
    // Tells the server the public half. From then on it answers only what is signed.
    async register() {
      const { publicKey } = await keys();
      const key = base64url(await subtle.exportKey('raw', publicKey));
      return ask('/api/key', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ key }) });
    },
  };
}
