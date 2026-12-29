// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// Builds maxlens.app into dist/site: a page per language, and the web app under /app/.
//   npm --prefix web run build && node site/build.mjs
// The link for donations goes in config.json. Without it there is no button; `--draft` shows where it will be.
// The Google Tag Manager id also goes there. count.js loads it with all cookies denied until the visitor accepts, and never under /app/.
// owner.json ({ name, nif, address, email }) is not in the repository: without it there is no privacy policy or legal notice.
import fs from 'node:fs'
import path from 'node:path'
import { createHash } from 'node:crypto'
import { fileURLToPath } from 'node:url'
import { build } from '../web/node_modules/vite/dist/node/index.js'
import { LANGS, TEXT, INPUTS, OUTPUTS, POPULAR } from './content.mjs'
import { LEGAL, SLUGS } from './legal.mjs'

const here = path.dirname(fileURLToPath(import.meta.url)), root = path.dirname(here), out = path.join(root, 'dist/site'), app = path.join(root, 'dist/web')
const CONFIG = JSON.parse(fs.readFileSync(path.join(here, 'config.json'), 'utf8')), GTM = CONFIG.gtm || ''
const DONATE = CONFIG.donate || (process.argv.includes('--draft') ? '#donate' : '')
if (GTM && !/^GTM-[A-Z0-9]+$/.test(GTM)) throw new Error('The Tag Manager id looks like GTM-ABC1234')
if (DONATE && !/^(https:\/\/|#)/.test(DONATE)) throw new Error('The donation link must start with https://')
const OWNER = fs.existsSync(path.join(here, 'owner.json')) ? JSON.parse(fs.readFileSync(path.join(here, 'owner.json'), 'utf8')) : null
if (!OWNER) console.warn('No site/owner.json: the privacy policy and the legal notice are left out')
else for (const k of ['name', 'nif', 'address', 'email']) if (!OWNER[k]) throw new Error(`site/owner.json has no ${k}`)
const SITE = 'https://maxlens.app', CODE = 'https://github.com/MideasDev/maxlens', TOOLS = { en: 'https://toucankit.com/', es: 'https://toucankit.com/es/', pt: 'https://toucankit.com/pt/', fr: 'https://toucankit.com/fr/', de: 'https://toucankit.com/de/' }
if (!fs.existsSync(path.join(app, 'index.html'))) { console.error('Build the web app first: npm --prefix web run build'); process.exit(1) }

// Every language must say the same things.
const shape = v => typeof v === 'function' ? 'f' : Array.isArray(v) ? v.map(shape) : v && typeof v === 'object' ? Object.fromEntries(Object.keys(v).sort().map(k => [k, shape(v[k])])) : typeof v
for (const l of Object.keys(LANGS)) if (JSON.stringify(shape(TEXT[l])) !== JSON.stringify(shape(TEXT.en))) throw new Error(`Texts of ${l} do not match those of en`)
const legalPage = (l, kind) => LEGAL[l][kind]({ o: Object.fromEntries(Object.entries(OWNER || {}).map(([k, v]) => [k, esc(v)])), mail: `<a href="mailto:${esc(OWNER?.email ?? '')}">${esc(OWNER?.email ?? '')}</a>`, code: CODE })

fs.rmSync(out, { recursive: true, force: true })
fs.mkdirSync(path.join(out, 'assets'), { recursive: true })
fs.cpSync(app, path.join(out, 'app'), { recursive: true })
fs.copyFileSync(path.join(here, 'assets/camera.glb'), path.join(out, 'camera.glb'))
fs.copyFileSync(path.join(root, 'LICENSE'), path.join(out, 'LICENSE.txt'))

/** Copies a file under a name that changes with its contents, so that it can be cached forever. */
const put = (name, data) => { const p = path.parse(name), n = `/assets/${p.name}.${createHash('sha256').update(data).digest('hex').slice(0, 8)}${p.ext}`; fs.writeFileSync(path.join(out, n), data); return n }
const A = {}
for (const f of fs.readdirSync(path.join(here, 'assets')).filter(f => /\.(webp|woff2|jpg|bin)$/.test(f))) A[f] = put(f, fs.readFileSync(path.join(here, 'assets', f)))
fs.copyFileSync(path.join(here, 'assets/archivo-LICENSE.txt'), path.join(out, 'assets/archivo-LICENSE.txt'))
const css = put('site.css', fs.readFileSync(path.join(here, 'site.css'), 'utf8').replace(/url\(([\w.-]+)\)/g, (_, f) => `url(${A[f]})`))
const done = await build({ configFile: false, logLevel: 'warn', root: here, publicDir: false, resolve: { alias: { three: path.join(root, 'web/node_modules/three') } }, build: { outDir: out, emptyOutDir: false, target: 'es2022', assetsInlineLimit: 0, modulePreload: false, chunkSizeWarningLimit: 900, rollupOptions: { input: { site: path.join(here, 'site.js'), count: path.join(here, 'count.js') }, output: { entryFileNames: 'assets/[name].[hash].js', chunkFileNames: 'assets/[name].[hash].js' } } } })
const [js, countJs] = ['site', 'count'].map(n => `/${done.output.find(f => f.isEntry && f.name === n).fileName}`)
for (const f of ['icon.png', 'icon-192.png', 'icon-square.png']) fs.copyFileSync(path.join(root, 'web/public', f), path.join(out, f))

const esc = s => String(s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c])
const url = l => l === 'en' ? '/' : `/${l}/`
const legalUrl = (l, kind) => `${url(l)}${SLUGS[kind][l]}/`
for (const l of Object.keys(LANGS)) for (const k of Object.keys(SLUGS)) if (JSON.stringify(shape(legalPage(l, k))) !== JSON.stringify(shape(legalPage('en', k)))) throw new Error(`The page ${k} of ${l} does not match that of en`)
const name = f => f === 'max' ? '.max' : f.toUpperCase()
const icon = '<img src="/icon-192.png" alt="" width="32" height="32">'

const head = (l, t, extra = '') => `<!doctype html>
<html lang="${l}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'self'${GTM && ' https://www.googletagmanager.com'}; style-src 'self'; img-src 'self' blob:${GTM && ' https://*.google-analytics.com https://www.googletagmanager.com'}; font-src 'self'; connect-src 'self'${GTM && ' https://*.google-analytics.com https://*.analytics.google.com https://www.googletagmanager.com'}; form-action 'none'; base-uri 'none'">
<title>${esc(t.title)}</title>
<meta name="theme-color" content="#122126">
<link rel="icon" href="/icon.png"><link rel="apple-touch-icon" href="/icon-square.png">
<link rel="preload" href="${A['archivo.woff2']}" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="${css}">
${extra}</head>
`

/** The end of every page. `to` gives the address of this same page in another language. */
function foot(l, to) {
  const t = TEXT[l]
  return `<footer>
  <p class="links">${DONATE ? `<a href="${esc(DONATE)}">${t.donate.cta}</a>` : ''}<a href="${CODE}">${t.foot.code}</a><a href="${TOOLS[l]}">${t.foot.tools}</a></p>
  <nav class="langs" aria-label="${t.language}">${Object.entries(LANGS).map(([k, n]) => `<a href="${to(k)}" lang="${k}" hreflang="${k}"${k === l ? ' aria-current="page"' : ''}>${n}</a>`).join('')}</nav>
  <p class="links"><span>${t.foot.by} <a href="https://www.elalmacendeideas.es/">elalmacendeideas.es</a></span>${OWNER ? Object.keys(SLUGS).map(k => `<a href="${legalUrl(l, k)}">${legalPage(l, k).nav}</a>`).join('') : ''}${GTM && `<button id="recount" type="button" hidden>${t.count.again}</button>`}</p>
  <p class="fine">${t.foot.mark}</p>
</footer>
${GTM && `<div id="count" role="region" aria-label="${t.count.again}" data-gtm="${GTM}" hidden><p>${t.count.p} <a href="${OWNER ? `${legalUrl(l, 'privacy')}#cookies` : `${url(l)}#faq`}">${t.count.more}</a></p><div><button type="button" value="no">${t.count.no}</button><button type="button" value="yes">${t.count.yes}</button></div></div>
`}
`
}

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
<script type="application/ld+json">${JSON.stringify(data).replace(/</g, '\\u003c')}</script>
<script type="module" src="${js}"></script>
`) + `<body>
<a class="skip" href="#main">${t.skip}</a>
<header class="top">
  <a class="brand" href="${url(l)}">${icon}<b>MaxLens</b></a>
  <nav><a href="#convert">${t.nav.convert}</a><a href="#formats">${t.nav.formats}</a><a href="#platforms">${t.nav.mac}</a><a href="#faq">${t.nav.faq}</a></nav>
  <a class="btn small" href="${go()}">${t.nav.app}</a>
</header>
<main id="main">
<div class="stage" data-poster>
  <div class="view"><picture><source srcset="${A['camera-tall.webp']}" media="(max-width: 900px)"><img class="poster" src="${A['camera-wide.webp']}" width="2000" height="1125" alt="" fetchpriority="high"></picture><canvas id="model" role="img" aria-label="${esc(t.hero.alt)}"></canvas><span class="ring" aria-hidden="true"></span></div>
  <section class="chapter hero on">
    <div class="say">
      <h1>${t.hero.h1}</h1>
      <p class="lead">${t.hero.lead}</p>
      <p class="acts"><a class="btn" href="${go()}">${t.hero.cta}</a><a class="more" href="${go()}&amp;sample=camera">${t.hero.more}</a></p>
      <p class="note">${t.hero.note}</p>
    </div>
    <p class="hint">${t.hero.hint}</p>
  </section>
  <section class="chapter"><div class="say"><h2>${t.inside.h2}</h2><p class="lead">${t.inside.p}</p></div></section>
  <section class="chapter"><div class="say"><h2>${t.parts.h2}</h2><p class="lead">${t.parts.p}</p></div></section>
  <section class="chapter pick" id="convert" data-lang="${l}">
    <div class="say">
      <h2>${t.pick.h2}</h2>
      <fieldset><legend>${t.pick.have}</legend><div class="chips">${chips('have', INPUTS, 'max')}</div></fieldset>
      <fieldset><legend>${t.pick.need}</legend><div class="chips">${chips('need', OUTPUTS, 'fbx')}</div></fieldset>
      <p class="answer"><a class="btn" id="go" href="${go('fbx')}">${t.pick.go('.max', 'FBX')}</a><span id="use">${t.uses.fbx}</span></p>
      <p class="note live-only">${t.pick.show}</p>
    </div>
  </section>
  <template id="words">${esc(JSON.stringify({ go: t.pick.go('{a}', '{b}'), uses: t.uses }))}</template>
  <template id="files">${esc(JSON.stringify({ model: A['camera.bin'], light: A['camera-light.webp'], small: A['camera-light-small.webp'] }))}</template>
</div>

<!-- A short list for whoever is already here: the page of each conversion is in ToucanKit. -->
<section class="popular">
  <h2>${t.popular.h2}</h2>
  <ul>${POPULAR.map(k => { const [a, b] = k.split('-'); return `<li><a href="${go(b)}">${t.pick.go(a.toUpperCase(), b.toUpperCase())}</a><p>${t.popular.why[k]}</p></li>` }).join('')}</ul>
</section>

<section class="honest">
  <div><h2>${t.honest.h2}</h2><p>${t.honest.p}</p></div>
  <p class="proof"><b>${t.honest.big}</b> ${t.honest.small}</p>
</section>

<section class="look">
  <picture><source srcset="${A[`app-${l}-dark.webp`]}" media="(prefers-color-scheme: dark)"><img src="${A[`app-${l}-light.webp`]}" width="1500" height="873" alt="${esc(t.folders.alt)}" loading="lazy"></picture>
  <div><h2>${t.folders.h2}</h2><p>${t.folders.p}</p></div>
</section>

<section class="formats" id="formats">
  <h2>${t.formats.h2}</h2>
  <table><thead><tr><th scope="col">${t.formats.col[0]}</th><th scope="col">${t.formats.col[1]}</th></tr></thead><tbody>
${INPUTS.map(f => `  <tr><th scope="row">${f === 'glb' ? 'GLB, glTF' : name(f)}</th><td>${t.formats.rows[f]}</td></tr>`).join('\n')}
  </tbody></table>
  <p>${t.formats.out}</p>
</section>

<section class="platforms" id="platforms">
  <div class="intro"><h2>${t.platforms.h2}</h2><p>${t.platforms.p}</p></div>
  <dl>${t.platforms.items.map(([a, b], i) => `<div data-os="${['windows', 'mac', 'linux', 'phone'][i]}"><dt>${a}</dt><dd>${b}</dd></div>`).join('')}</dl>
  <p class="native">${t.platforms.mac} <a href="${CODE}">${t.platforms.link}</a></p>
</section>

<section class="two">
  <div id="donate" class="donate"><h2>${t.donate.h2}</h2>${DONATE ? `<p>${t.donate.p}</p><p><a class="btn" href="${esc(DONATE)}"${DONATE[0] === '#' ? '' : ' rel="noopener"'}>${t.donate.cta}</a></p><p class="note">${t.donate.help} <a href="${CODE}/issues/new">${t.donate.report}</a></p>` : `<p>${t.donate.plain}</p><p><a class="more" href="${CODE}/issues/new">${t.donate.report}</a></p>`}</div>
  <div><h2>${t.free.h2}</h2><p>${t.free.p}</p><p><a class="more" href="${CODE}">${t.free.link}</a></p></div>
</section>

<section class="faq" id="faq">
  <h2>${t.faq.h2}</h2>
  <div>${t.faq.items.map(([q, a]) => `<details><summary>${q}</summary><p>${a}</p></details>`).join('\n')}</div>
</section>

<section class="end"><h2>${t.end.h2}</h2><a class="btn" href="${go()}">${t.end.cta}</a></section>
</main>
${foot(l, url)}</body>
</html>
`
}

/** Privacy policy and legal notice: to be read, not to be found in a search, since they carry personal details. */
function plain(l, kind) {
  const t = TEXT[l], p = legalPage(l, kind)
  const body = b => typeof b === 'string' ? b : `${b.before}<table><thead><tr>${b.head.map(h => `<th scope="col">${h}</th>`).join('')}</tr></thead><tbody>${b.rows.map(([n, ...c]) => `<tr><th scope="row">${n}</th>${c.map(x => `<td>${x}</td>`).join('')}</tr>`).join('')}</tbody></table>`
  return head(l, { title: `${p.h1} | MaxLens` }, `<meta name="robots" content="noindex">
<link rel="canonical" href="${SITE}${legalUrl(l, kind)}">
${GTM && `<script type="module" src="${countJs}"></script>
`}`) + `<body>
<a class="skip" href="#main">${t.skip}</a>
<header class="top"><a class="brand" href="${url(l)}">${icon}<b>MaxLens</b></a><a class="btn small" href="/app/?lang=${l}">${t.nav.app}</a></header>
<main id="main" class="plain">
<h1>${p.h1}</h1>
<p class="note">${LEGAL[l].updated}</p>
<p>${p.intro}</p>
${p.parts.map(([h, b]) => `<h2${b.cookies ? ' id="cookies"' : ''}>${h}</h2>\n${body(b)}`).join('\n')}
<p><a class="more" href="${url(l)}">${LEGAL[l].back}</a></p>
</main>
${foot(l, k => legalUrl(k, kind))}</body>
</html>
`
}

if (OWNER) for (const l of Object.keys(LANGS)) for (const k of Object.keys(SLUGS)) { const d = path.join(out, legalUrl(l, k)); fs.mkdirSync(d, { recursive: true }); fs.writeFileSync(path.join(d, 'index.html'), plain(l, k)) }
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
