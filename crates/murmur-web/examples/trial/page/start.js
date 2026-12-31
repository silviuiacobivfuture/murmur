// Shows one step at a time, and finds out by itself when the phone trusts the
// certificate.
'use strict';

const byId = (id) => document.getElementById(id);
const app = document.body.dataset.app;
// An iPad says that it is a Mac.
const isApple = /iPhone|iPad/.test(navigator.userAgent) || (navigator.userAgent.includes('Macintosh') && navigator.maxTouchPoints > 1);
const steps = [...document.querySelectorAll('section')].filter((step) => step.dataset.for.split(' ').includes(isApple ? 'iphone' : 'other'));
let at = Math.min(Number(sessionStorage.getItem('at')) || 0, steps.length - 1);

function show() {
  for (const step of document.querySelectorAll('section')) step.hidden = step !== steps[at];
  byId('where').textContent = `Step ${at + 1} of ${steps.length}`;
  byId('next').hidden = at === steps.length - 1;
  byId('back').hidden = at === 0;
  sessionStorage.setItem('at', at);
}

byId('next').addEventListener('click', () => { at += 1; show(); });
byId('back').addEventListener('click', () => { at -= 1; show(); });

async function look() {
  if (at === steps.length - 1) {
    try {
      // Without trust, this fails and nobody is asked.
      await fetch(`${app}/ping`, { mode: 'no-cors', cache: 'no-store' });
      byId('state').textContent = 'Your phone trusts the certificate.';
      byId('open').href = `${app}/?who=${who}`;
      byId('open').hidden = false;
      await report('trusted', true).catch(() => {});
      return;
    } catch (error) {
      byId('state').textContent = 'Your phone does not trust the certificate yet. Do the steps before this one. This page looks again by itself.';
      await report('trusted', false, error.message).catch(() => {});
    }
  }
  setTimeout(look, 2000);
}

show();
look();
