// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// Keeps a complete copy of this version so MaxLens opens without a connection.
// FILES and VERSION are filled in by vite.config.js.
const FILES = __FILES__
const CACHE = 'maxlens-__VERSION__'

addEventListener('install', e => e.waitUntil(caches.open(CACHE).then(c => c.addAll(FILES.map(f => new Request(f, { cache: 'reload' }))))))
addEventListener('message', e => { if (e.data === 'activate') skipWaiting() })
addEventListener('activate', e => e.waitUntil((async () => {
  for (const k of await caches.keys()) if (k.startsWith('maxlens-') && k !== CACHE) await caches.delete(k)
  await clients.claim()
})()))
addEventListener('fetch', e => {
  const url = new URL(e.request.url)
  if (e.request.method !== 'GET' || url.origin !== location.origin || !url.href.startsWith(registration.scope)) return
  e.respondWith((async () => {
    const cache = await caches.open(CACHE)
    const hit = await cache.match(e.request.mode === 'navigate' ? './' : e.request, { ignoreSearch: true })
    return hit || fetch(e.request)
  })())
})
