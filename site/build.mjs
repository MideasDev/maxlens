// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// Builds maxlens.app into dist/site: a page per language, and the web app under /app/.
//   npm --prefix web run build && node site/build.mjs
import fs from 'node:fs'
import path from 'node:path'
import { createHash } from 'node:crypto'
import { fileURLToPath } from 'node:url'
import { LANGS, TEXT, INPUTS, OUTPUTS } from './content.mjs'

const here = path.dirname(fileURLToPath(import.meta.url)), root = path.dirname(here), out = path.join(root, 'dist/site'), app = path.join(root, 'dist/web')
const SITE = 'https://maxlens.app', CODE = 'https://github.com/MideasDev/maxlens', TOOLS = { en: 'https://toucankit.com/', es: 'https://toucankit.com/es/', pt: 'https://toucankit.com/pt/', fr: 'https://toucankit.com/fr/', de: 'https://toucankit.com/de/' }
if (!fs.existsSync(path.join(app, 'index.html'))) { console.error('Build the web app first: npm --prefix web run build'); process.exit(1) }

// Every language must say the same things.
const shape = v => typeof v === 'function' ? 'f' : Array.isArray(v) ? v.map(shape) : v && typeof v === 'object' ? Object.fromEntries(Object.keys(v).sort().map(k => [k, shape(v[k])])) : typeof v
for (const l of Object.keys(LANGS)) if (JSON.stringify(shape(TEXT[l])) !== JSON.stringify(shape(TEXT.en))) throw new Error(`Texts of ${l} do not match those of en`)

fs.rmSync(out, { recursive: true, force: true })
fs.mkdirSync(path.join(out, 'assets'), { recursive: true })
fs.cpSync(app, path.join(out, 'app'), { recursive: true })
fs.copyFileSync(path.join(root, 'LICENSE'), path.join(out, 'LICENSE.txt'))

/** Copies a file under a name that changes with its contents, so that it can be cached forever. */
const put = (name, data) => { const p = path.parse(name), n = `/assets/${p.name}.${createHash('sha256').update(data).digest('hex').slice(0, 8)}${p.ext}`; fs.writeFileSync(path.join(out, n), data); return n }
const A = {}
for (const f of fs.readdirSync(path.join(here, 'assets')).filter(f => /\.(webp|woff2|jpg)$/.test(f))) A[f] = put(f, fs.readFileSync(path.join(here, 'assets', f)))
fs.copyFileSync(path.join(here, 'assets/archivo-LICENSE.txt'), path.join(out, 'assets/archivo-LICENSE.txt'))
const css = put('site.css', fs.readFileSync(path.join(here, 'site.css'), 'utf8').replace(/url\(([\w.-]+)\)/g, (_, f) => `url(${A[f]})`))
const js = put('site.js', fs.readFileSync(path.join(here, 'site.js')))
for (const f of ['icon.png', 'icon-192.png', 'icon-square.png']) fs.copyFileSync(path.join(root, 'web/public', f), path.join(out, f))

const esc = s => String(s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c])
const url = l => l === 'en' ? '/' : `/${l}/`
const name = f => f === 'max' ? '.max' : f.toUpperCase()
const icon = '<img src="/icon-192.png" alt="" width="32" height="32">'

const head = (l, t, extra = '') => `<!doctype html>
<html lang="${l}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; font-src 'self'; form-action 'none'; base-uri 'none'">
<title>${esc(t.title)}</title>
<meta name="theme-color" content="#122126">
<link rel="icon" href="/icon.png"><link rel="apple-touch-icon" href="/icon-square.png">
<link rel="preload" href="${A['archivo.woff2']}" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="${css}">
${extra}</head>
`

function page(l) {
  const t = TEXT[l], go = to => `/app/?lang=${l}${to ? `&amp;to=${to}` : ''}`
  const data = { '@context': 'https://schema.org', '@graph': [
    { '@type': 'WebApplication', name: 'MaxLens', url: SITE + url(l), description: t.desc, inLanguage: l, applicationCategory: 'DesignApplication', operatingSystem: 'Windows, macOS, Linux', browserRequirements: 'WebAssembly, WebGL', isAccessibleForFree: true, license: 'https://www.gnu.org/licenses/gpl-3.0.html', image: SITE + A['share.jpg'], offers: { '@type': 'Offer', price: 0, priceCurrency: 'EUR' } },
    { '@type': 'FAQPage', inLanguage: l, mainEntity: t.faq.items.map(([q, a]) => ({ '@type': 'Question', name: q, acceptedAnswer: { '@type': 'Answer', text: a } })) },
  ] }
  const chips = (group, list, on) => list.map(f => `<label><input type="radio" name="${group}" value="${f}"${f === on ? ' checked' : ''}><span>${name(f)}</span></label>`).join('')
  return head(l, t, `<meta name="description" content="${esc(t.desc)}">
<link rel="canonical" href="${SITE}${url(l)}">
${Object.keys(LANGS).map(k => `<link rel="alternate" hreflang="${k}" href="${SITE}${url(k)}">`).join('\n')}
<link rel="alternate" hreflang="x-default" href="${SITE}/">
<meta property="og:type" content="website"><meta property="og:site_name" content="MaxLens"><meta property="og:title" content="${esc(t.title)}"><meta property="og:description" content="${esc(t.desc)}"><meta property="og:url" content="${SITE}${url(l)}"><meta property="og:image" content="${SITE}${A['share.jpg']}"><meta property="og:image:width" content="1200"><meta property="og:image:height" content="630"><meta name="twitter:card" content="summary_large_image">
<link rel="preload" as="image" imagesrcset="${A['car-850.webp']} 850w, ${A['car-1700.webp']} 1700w" imagesizes="(max-width: 900px) 100vw, 62vw">
<script type="application/ld+json">${JSON.stringify(data).replace(/</g, '\\u003c')}</script>
<script type="module" src="${js}"></script>
`) + `<body>
<a class="skip" href="#main">${t.skip}</a>
<header class="top">
  <a class="brand" href="${url(l)}">${icon}<b>MaxLens</b></a>
  <nav><a href="#convert">${t.nav.convert}</a><a href="#formats">${t.nav.formats}</a><a href="#mac">${t.nav.mac}</a><a href="#faq">${t.nav.faq}</a></nav>
  <a class="btn small" href="${go()}">${t.nav.app}</a>
</header>
<main id="main">
<section class="hero">
  <div class="say">
    <h1>${t.hero.h1}</h1>
    <p class="lead">${t.hero.lead}</p>
    <p class="acts"><a class="btn" href="${go()}">${t.hero.cta}</a><a class="more" href="#formats">${t.hero.more}</a></p>
    <p class="note">${t.hero.note}</p>
  </div>
  <figure class="lens" role="img" aria-label="${esc(t.hero.alt)}">
    <img class="car" src="${A['car-850.webp']}" srcset="${A['car-850.webp']} 850w, ${A['car-1700.webp']} 1700w" sizes="(max-width: 900px) 100vw, 62vw" width="1700" height="1177" alt="" fetchpriority="high">
    <img class="mesh" data-src="${A['car-mesh-700.webp']}" data-srcset="${A['car-mesh-700.webp']} 700w, ${A['car-mesh-1200.webp']} 1200w" sizes="(max-width: 900px) 100vw, 62vw" width="1200" height="831" alt="">
    <span class="ring"></span>
    <figcaption>${t.hero.hint}</figcaption>
  </figure>
</section>

<section class="pick" id="convert" data-lang="${l}">
  <h2>${t.pick.h2}</h2>
  <div class="sets">
    <fieldset><legend>${t.pick.have}</legend><div class="chips">${chips('have', INPUTS, 'max')}</div></fieldset>
    <fieldset><legend>${t.pick.need}</legend><div class="chips">${chips('need', OUTPUTS, 'fbx')}</div></fieldset>
  </div>
  <p class="answer"><a class="btn" id="go" href="${go('fbx')}">${t.pick.go('.max', 'FBX')}</a><span id="use">${t.uses.fbx}</span></p>
  <template id="words">${esc(JSON.stringify({ go: t.pick.go('{a}', '{b}'), uses: t.uses }))}</template>
</section>

<section class="honest">
  <div><h2>${t.honest.h2}</h2><p>${t.honest.p}</p></div>
  <p class="proof"><b>${t.honest.big}</b> ${t.honest.small}</p>
</section>

<section class="look">
  <picture><source srcset="${A[`app-${l}-dark.webp`]}" media="(prefers-color-scheme: dark)"><img src="${A[`app-${l}-light.webp`]}" width="1500" height="873" alt="${esc(t.app.alt)}" loading="lazy"></picture>
  <div><h2>${t.look.h2}</h2><dl>${t.look.items.map(([a, b]) => `<div><dt>${a}</dt><dd>${b}</dd></div>`).join('')}</dl></div>
</section>

<section class="formats" id="formats">
  <h2>${t.formats.h2}</h2>
  <table><thead><tr><th scope="col">${t.formats.col[0]}</th><th scope="col">${t.formats.col[1]}</th></tr></thead><tbody>
${INPUTS.map(f => `  <tr><th scope="row">${f === 'glb' ? 'GLB, glTF' : name(f)}</th><td>${t.formats.rows[f]}</td></tr>`).join('\n')}
  </tbody></table>
  <p>${t.formats.out}</p>
</section>

<section class="two">
  <div id="mac"><h2>${t.mac.h2}</h2><p>${t.mac.p}</p><p class="note">${t.mac.note}</p><p><a class="more" href="${CODE}">${t.mac.link}</a></p></div>
  <div><h2>${t.free.h2}</h2><p>${t.free.p}</p><p><a class="more" href="${CODE}">${t.free.link}</a></p></div>
</section>

<section class="faq" id="faq">
  <h2>${t.faq.h2}</h2>
  <div>${t.faq.items.map(([q, a]) => `<details><summary>${q}</summary><p>${a}</p></details>`).join('\n')}</div>
</section>

<section class="end"><h2>${t.end.h2}</h2><a class="btn" href="${go()}">${t.end.cta}</a></section>
</main>
<footer>
  <p class="links"><a href="${CODE}">${t.foot.code}</a><a href="${TOOLS[l]}">${t.foot.tools}</a></p>
  <nav class="langs" aria-label="${t.language}">${Object.entries(LANGS).map(([k, n]) => `<a href="${url(k)}" lang="${k}" hreflang="${k}"${k === l ? ' aria-current="page"' : ''}>${n}</a>`).join('')}</nav>
  <p class="fine">${t.foot.mark} ${t.foot.car}</p>
</footer>
</body>
</html>
`
}

for (const l of Object.keys(LANGS)) { const d = path.join(out, url(l)); fs.mkdirSync(d, { recursive: true }); fs.writeFileSync(path.join(d, 'index.html'), page(l)) }
fs.writeFileSync(path.join(out, '404.html'), head('en', { title: `MaxLens: ${TEXT.en.lost.h1}` }, '<meta name="robots" content="noindex">\n') + `<body class="lost"><main>${icon}${Object.keys(LANGS).map(l => `<p lang="${l}">${TEXT[l].lost.h1}. <a href="${url(l)}">${TEXT[l].lost.back}</a></p>`).join('')}</main></body></html>\n`)
fs.writeFileSync(path.join(out, 'robots.txt'), `User-agent: *\nAllow: /\n\nSitemap: ${SITE}/sitemap.xml\n`)
fs.writeFileSync(path.join(out, 'sitemap.xml'), `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">\n${Object.keys(LANGS).map(l => `<url><loc>${SITE}${url(l)}</loc>${Object.keys(LANGS).map(k => `<xhtml:link rel="alternate" hreflang="${k}" href="${SITE}${url(k)}"/>`).join('')}</url>`).join('\n')}\n</urlset>\n`)
// The page to find in a search is the one that explains it, not the empty app.
fs.writeFileSync(path.join(out, '_headers'), `/*
  X-Content-Type-Options: nosniff
  Referrer-Policy: strict-origin-when-cross-origin
  Permissions-Policy: camera=(), microphone=(), geolocation=()
  X-Frame-Options: SAMEORIGIN

/assets/*
  Cache-Control: public, max-age=31536000, immutable

/app/
  X-Robots-Tag: noindex

/app/assets/*
  Cache-Control: public, max-age=31536000, immutable
`)
console.log(`site ok: ${Object.keys(LANGS).length} languages → ${path.relative(process.cwd(), out) || out}`)
