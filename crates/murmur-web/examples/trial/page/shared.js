// Who reports, and how. The two pages and the trial itself use the same.
'use strict';

const newId = () => Array.from(crypto.getRandomValues(new Uint8Array(16)), (one) => one.toString(16).padStart(2, '0')).join('');
const isApp = () => navigator.standalone === true || matchMedia('(display-mode: standalone)').matches;

function whoIsThis() {
  const given = new URLSearchParams(location.search).get('who');
  const who = given || localStorage.getItem('who') || newId();
  localStorage.setItem('who', who);
  return who;
}

let who = whoIsThis();

async function tell(path, what) {
  const answer = await fetch(path, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ who, app: isApp(), ...what }) });
  if (!answer.ok) throw new Error(await answer.text());
  return answer.json();
}

const report = (what, ok, detail = '') => tell('/report', { what, found: { ok, detail: String(detail) } });
