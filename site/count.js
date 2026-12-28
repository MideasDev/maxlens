// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// Visit statistics with Google Tag Manager. Nothing is requested from Google until the visitor accepts,
// and the viewer under /app/ never loads this file.
const box = document.querySelector('#count'), KEY = 'maxlens-count'
const saved = () => { try { return localStorage.getItem(KEY) } catch { return null } }

function load(id) {
  const data = window.dataLayer = window.dataLayer || []
  function gtag() { data.push(arguments) } // Google expects the arguments object itself
  gtag('consent', 'default', { ad_storage: 'denied', ad_user_data: 'denied', ad_personalization: 'denied', analytics_storage: 'granted' })
  data.push({ 'gtm.start': Date.now(), event: 'gtm.js' })
  gtag('js', new Date())
  const s = document.createElement('script'); s.async = true; s.src = `https://www.googletagmanager.com/gtm.js?id=${id}`
  document.head.append(s)
}
function forget() {
  const hosts = ['', `; domain=${location.hostname}`, `; domain=.${location.hostname}`]
  for (const c of document.cookie.split(';')) { const n = c.split('=')[0].trim(); if (/^_ga/.test(n)) for (const h of hosts) document.cookie = `${n}=; max-age=0; path=/${h}` }
}

if (box) {
  const again = document.querySelector('#recount')
  let loaded = false
  const start = () => { if (!loaded) { loaded = true; load(box.dataset.gtm) } }
  const answer = yes => {
    try { localStorage.setItem(KEY, yes ? 'yes' : 'no') } catch { /* asks again on the next page */ }
    box.hidden = true
    if (yes) start(); else { forget(); if (loaded) location.reload() }
  }
  box.querySelector('[value=yes]').onclick = () => answer(true)
  box.querySelector('[value=no]').onclick = () => answer(false)
  again.hidden = false; again.onclick = () => { box.hidden = false; box.querySelector('button').focus() }
  if (saved() === 'yes') start(); else if (saved() !== 'no') box.hidden = false
}
