// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// What turns the page into an installed app: offline copy, install button and opening files from the desktop.
export function setupApp({ accept, embedded, installButton, updateBox }) {
  // Double-clicked .max files (Chrome and Edge on Windows, Linux, macOS and ChromeOS).
  window.launchQueue?.setConsumer(async ({ files }) => {
    if (files?.length) accept(await Promise.all(files.map(h => h.getFile())))
  })

  // A framed copy is a visit, not an app: it must not download everything for offline use.
  if (embedded) return

  let prompt
  addEventListener('beforeinstallprompt', e => { e.preventDefault(); prompt = e; installButton.hidden = false })
  addEventListener('appinstalled', () => { installButton.hidden = true })
  installButton.onclick = async () => { await prompt?.prompt(); prompt = null; installButton.hidden = true }

  if (!import.meta.env.PROD || !('serviceWorker' in navigator)) return
  navigator.serviceWorker.register('./sw.js').then(reg => {
    // Never swap versions under an open scene: the user decides when to reload.
    const offer = w => { if (!navigator.serviceWorker.controller) return; updateBox.hidden = false; updateBox.querySelector('button').onclick = () => { navigator.serviceWorker.addEventListener('controllerchange', () => location.reload(), { once: true }); w.postMessage('activate') } }
    if (reg.waiting) offer(reg.waiting)
    reg.addEventListener('updatefound', () => { const w = reg.installing; w.addEventListener('statechange', () => { if (w.state === 'installed') offer(w) }) })
    // Installed apps can stay open for days.
    addEventListener('visibilitychange', () => { if (document.visibilityState === 'visible') reg.update().catch(() => {}) })
  }).catch(e => console.warn('Offline copy unavailable', e))
}
