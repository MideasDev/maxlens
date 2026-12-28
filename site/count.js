// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// Visit statistics with Google Tag Manager and Consent Mode v2 (advanced): Google loads on every page with all cookies
// denied and only gets notices without cookies; accepting allows the analytics cookies, never the advertising ones.
// The viewer under /app/ does not load this file.
const box = document.querySelector('#count'), KEY = 'maxlens-count'
const saved = () => { try { return localStorage.getItem(KEY) } catch { return null } }
const data = window.dataLayer = window.dataLayer || []
function gtag() { data.push(arguments) } // Google expects the arguments object itself
const allow = yes => gtag('consent', 'update', { analytics_storage: yes ? 'granted' : 'denied' })

function forget() {
  const hosts = ['', `; domain=${location.hostname}`, `; domain=.${location.hostname}`]
  for (const c of document.cookie.split(';')) { const n = c.split('=')[0].trim(); if (/^_ga/.test(n)) for (const h of hosts) document.cookie = `${n}=; max-age=0; path=/${h}` }
}

if (box) {
  gtag('consent', 'default', { ad_storage: 'denied', ad_user_data: 'denied', ad_personalization: 'denied', analytics_storage: 'denied' })
  gtag('set', 'ads_data_redaction', true)
  if (saved() === 'yes') allow(true); else if (saved() !== 'no') box.hidden = false
  data.push({ 'gtm.start': Date.now(), event: 'gtm.js' })
  gtag('js', new Date())
  const s = document.createElement('script'); s.async = true; s.src = `https://www.googletagmanager.com/gtm.js?id=${box.dataset.gtm}`
  document.head.append(s)

  const answer = yes => {
    try { localStorage.setItem(KEY, yes ? 'yes' : 'no') } catch { /* asks again on the next page */ }
    box.hidden = true; allow(yes); if (!yes) forget()
  }
  box.querySelector('[value=yes]').onclick = () => answer(true)
  box.querySelector('[value=no]').onclick = () => answer(false)
  box.querySelector('a').onclick = () => { document.querySelector('#cookies').open = true }
  const again = document.querySelector('#recount')
  again.hidden = false; again.onclick = () => { box.hidden = false; box.querySelector('button').focus() }
}
