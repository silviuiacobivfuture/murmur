// The background part: opens the app without its machine, and shows what arrives.
'use strict';

const FILES = ['/app', '/app.js', '/shared.js', '/trial.css', '/icon-192.png'];
const PATIENCE = 4000;

const mark = async (what, detail) => {
  const marks = await caches.open('marks');
  await marks.put(`/mark/${what}`, new Response(JSON.stringify({ detail })));
};

self.addEventListener('install', (event) => {
  self.skipWaiting();
  event.waitUntil(caches.open('app').then((cache) => cache.addAll(FILES)));
});
self.addEventListener('activate', (event) => event.waitUntil(self.clients.claim()));

self.addEventListener('fetch', (event) => {
  const { request } = event;
  const url = new URL(request.url);
  if (request.method !== 'GET' || url.origin !== location.origin) return;
  const isPage = request.mode === 'navigate';
  if (!isPage && !FILES.includes(url.pathname)) return;
  event.respondWith((async () => {
    try {
      return await fetch(request, { signal: AbortSignal.timeout(PATIENCE) });
    } catch (error) {
      const cache = await caches.open('app');
      const kept = await cache.match(isPage ? '/app' : url.pathname);
      if (!kept) throw error;
      if (isPage) await mark('offline', '');
      return kept;
    }
  })());
});

self.addEventListener('push', (event) => {
  event.waitUntil((async () => {
    let text = { title: 'murmur', body: 'murmur trial: a notification without text' };
    try { text = event.data.json(); } catch { /* It is shown all the same: a phone ends the permission otherwise. */ }
    await self.registration.showNotification(text.title, { body: text.body, icon: '/icon-192.png', tag: 'murmur-trial' });
    const seconds = text.id ? `${((Date.now() - text.id) / 1000).toFixed(1)} s after it was sent` : 'without its text';
    await mark('push', seconds);
  })());
});

self.addEventListener('notificationclick', (event) => {
  event.notification.close();
  event.waitUntil((async () => {
    const [open] = await self.clients.matchAll({ type: 'window' });
    return open ? open.focus() : self.clients.openWindow('/app');
  })());
});
