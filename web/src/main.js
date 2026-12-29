// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

import { t, lang, num } from './i18n.js'
import { Viewer } from './viewer.js'
import { setupApp } from './app.js'

const $ = s => document.querySelector(s)
const el = (tag, props = {}, ...kids) => { const e = Object.assign(document.createElement(tag), props); for (const [k, v] of Object.entries(props)) if (k.startsWith('aria') || k === 'role') e.setAttribute(k, v); e.append(...kids.filter(k => k !== null && k !== undefined)); return e }
document.documentElement.lang = lang
document.title = t.docTitle
$('#files').setAttribute('aria-label', t.files)

// Another page of the same site can host MaxLens in a frame: ?embed=1&lang=es&theme=dark, and later
// postMessage({ theme: 'light' }). It is told only which formats were used, never anything about the files.
const query = new URLSearchParams(location.search), embedded = query.has('embed') && parent !== window
const simple = embedded && query.get('view') === 'convert'
const setTheme = v => { if (v === 'dark' || v === 'light') document.documentElement.dataset.theme = v }
const tell = data => { if (embedded) parent.postMessage({ source: 'maxlens', ...data }, location.origin) }
setTheme(query.get('theme'))
if (embedded) {
  document.documentElement.classList.add('embed')
  $('#full').hidden = false; $('#full').href = `./?lang=${lang}`
  // Only the converter: the rest of the tools live on the site of MaxLens.
  if (simple) { document.documentElement.classList.add('simple'); $('#full').href = `https://maxlens.app/app/?lang=${lang}`; $('#full').dataset.t = 'fullViewer' }
  addEventListener('message', e => { if (e.origin === location.origin && e.source === parent) setTheme(e.data?.theme) })
}
document.querySelectorAll('[data-t]').forEach(e => { e.textContent = t[e.dataset.t] })
$('#add').textContent = t.add

// ------------------------------------------------------------- core
const worker = new Worker(new URL('./worker.js', import.meta.url), { type: 'module' })
const waiting = new Map(); let seq = 0
worker.onmessage = ({ data }) => { const p = waiting.get(data.seq); waiting.delete(data.seq); data.error ? p.no(data.error) : p.yes(data.ok) }
const core = (job, args = {}, transfer = []) => new Promise((yes, no) => { waiting.set(++seq, { yes, no }); worker.postMessage({ job, seq, ...args }, transfer) })

// ------------------------------------------------------------- state
const store = { get: (k, d) => { try { return JSON.parse(localStorage.getItem('maxlens.' + k)) ?? d } catch { return d } }, set: (k, v) => { try { localStorage.setItem('maxlens.' + k, JSON.stringify(v)) } catch { /* private mode */ } } }
const METRES = { in: 0.0254, mm: 0.001, cm: 0.01, m: 1, ft: 0.3048 }
const FORMATS = ['glb', 'fbx', 'obj', 'usdz', 'stl', '3mf', 'ply']
const opt = { formats: store.get('formats', ['glb']), up: 0, flat: 0, textures: true, hidden: false }
// ?to=stl starts with that format chosen, without changing what the user had saved.
if (FORMATS.includes(query.get('to'))) opt.formats = [query.get('to')]
const files = [] // { id, name, file, scene, info, error, manual, unit, have, lacks }
const MODEL = /\.(max|3ds|fbx|obj|stl|ply|glb|gltf|3mf)$/i, SIDE = /\.(mtl|bin)$/i
// These say which unit they use. For the rest, what the user last chose for that format is remembered.
const EXACT = ['fbx', 'glb', 'gltf', '3mf']
const unitKey = metres => Object.keys(METRES).find(k => METRES[k] === metres)
const chosen = format => EXACT.includes(format) ? undefined : store.get(`unit.${format}`, format === 'max' ? store.get('unit', 'in') : undefined)
// OBJ and PLY do not say their unit. For whoever comes to make something printable it is millimetres; otherwise metres.
const printing = ['stl', '3mf'].includes(query.get('to')), loose = format => ['obj', 'ply'].includes(format)
const unitOf = i => chosen(i.format) ?? unitKey(i.unit) ?? (i.format === '3ds' ? 'in' : printing && loose(i.format) ? 'mm' : 'm')
const units = () => ({ ...Object.fromEntries(['max', '3ds', 'obj', 'stl', 'ply'].map(k => [k, METRES[chosen(k) ?? (k === '3ds' ? 'in' : printing && loose(k) ? 'mm' : '')]]).filter(x => x[1])), other: 1 })
const ups = {} // up axis chosen by hand for formats that do not declare it: 1 Y, 2 Z
const pool = new Map() // texture files by lower-case name
let active = null, tab = 'scene', picked, nextId = 1, busy = false
const style = { look: 'look', mesh: false, cut: 1 }
const viewer = new Viewer($('#view'), i => select(i))
viewer.covered = () => $('#tools').offsetParent ? $('#stage').clientHeight - $('#tools').offsetTop : 0

const stem = f => f.name.replace(MODEL, '')
/** Files that only differ in their extension keep it. */
const title = f => files.some(x => x !== f && stem(x).toLowerCase() === stem(f).toLowerCase()) ? f.name : stem(f)
const base = p => p.split(/[\\/]/).pop().toLowerCase()
const findTexture = p => {
  const b = base(p), s = b.replace(/\.[^.]*$/, '')
  return pool.get(b) || ['jpg', 'png', 'jpeg', 'tga', 'tif', 'bmp', 'psd'].map(e => pool.get(`${s}.${e}`)).find(Boolean)
}
const gather = async names => (await Promise.all(names.map(async (n, index) => { const f = n && findTexture(n); return f && { index, data: await f.arrayBuffer() } }))).filter(Boolean)

/** The .mtl of an OBJ or the .bin of a glTF, from everything that was added. */
async function companions(f, data) {
  if (!/\.(obj|gltf)$/i.test(f.name)) return []
  const names = await core('needs', { data }), found = []
  for (const name of names) { const b = base(name), s = pool.get(b) || pool.get(`${stem(f)}.${b.split('.').pop()}`.toLowerCase()); if (s) found.push({ name, data: await s.arrayBuffer() }) }
  f.lacks = names.filter(n => !found.some(x => x.name === n))
  return found
}
const reason = (f, e) => t.errors[e === 'unknown' && /\.max$/i.test(f.name) ? 'notMax' : e] || t.errors.damaged

function say(text) { const e = $('#toast'); e.textContent = text; e.hidden = false; clearTimeout(say.k); say.k = setTimeout(() => { e.hidden = true }, 7000) }
function wait(text) { $('#busy').hidden = !text; $('#busy span').textContent = text || '' }

// ------------------------------------------------------------- input
const IMG = /\.(jpe?g|png|tga|bmp|tiff?|psd|dds|gif|webp|hdr)$/i
/** `extras`: only what completes the open scene (textures, .mtl, .bin), not more scenes. */
async function accept(list, extras) {
  const max = extras ? [] : list.filter(f => MODEL.test(f.name)), side = list.filter(f => SIDE.test(f.name)), img = list.filter(f => IMG.test(f.name))
  for (const f of [...img, ...side]) pool.set(f.name.toLowerCase(), f)
  if (!max.length && !img.length && !side.length) return say(t.errors.none)
  if (side.length) for (const f of files) if (f.lacks?.length || f.error) unload(f)
  const added = max.filter(f => !files.some(x => x.file.name === f.name && x.file.size === f.size)).map(file => ({ id: nextId++, name: file.name, file }))
  files.push(...added)
  if (img.length && active?.scene) await refreshTextures()
  const again = !added.length && files.find(x => max.some(f => f.name === x.file.name && f.size === x.file.size))
  if (added.length || again) await open(added[0] || again); else if (active && !active.scene) await open(active); else render()
}
async function walk(entry, out) {
  if (entry.isFile) out.push(await new Promise((y, n) => entry.file(y, n)))
  else if (entry.isDirectory) { const r = entry.createReader(); for (;;) { const b = await new Promise((y, n) => r.readEntries(y, n)); if (!b.length) break; for (const e of b) await walk(e, out) } }
}
addEventListener('dragover', e => { e.preventDefault(); document.body.classList.add('over') })
addEventListener('dragleave', e => { if (!e.relatedTarget) document.body.classList.remove('over') })
addEventListener('drop', async e => {
  e.preventDefault(); document.body.classList.remove('over')
  const entries = [...e.dataTransfer.items].map(i => i.webkitGetAsEntry?.()).filter(Boolean), plain = [...e.dataTransfer.files], out = []
  if (entries.length) for (const x of entries) await walk(x, out); else out.push(...plain)
  accept(out)
})
for (const [b, i] of [['#pick', '#input'], ['#pickDir', '#inputDir'], ['#add', '#input']]) $(b).onclick = () => $(i).click()
let extras = false
for (const i of ['#input', '#inputDir']) $(i).onchange = e => { accept([...e.target.files], extras); extras = false; e.target.value = '' }
for (const b of ['#pick', '#pickDir', '#add']) $(b).addEventListener('click', () => { extras = false }, true)

async function open(f) {
  active = f; picked = undefined; render()
  if (f.error) return
  if (!f.scene) {
    wait(t.reading)
    try {
      const data = await f.file.arrayBuffer()
      const sides = await companions(f, data)
      let textures = []
      if (pool.size) textures = await gather(await core('names', { data, sides }))
      const r = await core('open', { id: f.id, data, sides, ups, textures })
      f.info = r.info; f.have = owned(f, textures); f.manual = new Map(); f.unit ??= unitOf(r.info)
      f.scene = viewer.build(r.info, r.meshes)
      await viewer.paint(f.scene, r.looks)
    } catch (e) { f.error = reason(f, e); if (typeof e !== 'string') console.error(e) }
    wait()
  }
  if (active !== f) return
  if (f.scene) { if (!f.told) { f.told = true; tell({ event: 'open' }) } $('#view').hidden = false; viewer.show(f.scene); viewer.style(style) }
  render()
  if (f.scene) viewer.frame() // once the side panel has taken its room
}
/** Indices of the textures at hand: inside the file or found among the added ones. */
const owned = (f, textures) => new Set([...f.info.inside.flatMap((v, i) => v ? [i] : []), ...textures.map(x => x.index)])
async function refreshTextures() {
  for (const f of files) if (f.scene) {
    const textures = await gather(f.info.textures.map((n, i) => f.info.inside[i] ? null : n))
    if (!textures.length) continue
    f.have = owned(f, textures)
    await viewer.paint(f.scene, await core('textures', { id: f.id, textures }))
  }
  render()
}
/** Forget what was read, so that opening it again starts from the file. */
function unload(f) { if (f.scene) { viewer.dispose(f.scene); core('close', { id: f.id }) } f.scene = f.error = undefined }
function close(f) {
  files.splice(files.indexOf(f), 1)
  unload(f)
  if (active === f) { active = null; files.length ? open(files[0]) : render() } else render()
}

// ------------------------------------------------------------- objects
const isOn = (f, i) => f.manual.get(i) ?? !f.info.nodes[i].hidden
const family = (f, i) => { const out = [i]; for (let k = 0; k < out.length; k++) f.info.nodes.forEach((n, j) => { if (n.parent === out[k] && !out.includes(j)) out.push(j) }); return out }
function setOn(f, list, on) {
  for (const i of list) { on === !f.info.nodes[i].hidden ? f.manual.delete(i) : f.manual.set(i, on); const n = f.scene.nodes[i]; if (n) n.visible = on }
  if (style.mesh) viewer.style(style)
  viewer.draw(); render()
}
function select(i) { if (simple) return; picked = i; viewer.select(i); renderCard(); document.querySelectorAll('.node').forEach(e => e.classList.toggle('on', +e.dataset.i === i)); if (i !== undefined) document.querySelector(`.node[data-i="${i}"]`)?.scrollIntoView({ block: 'nearest' }) }

// ------------------------------------------------------------- conversion
function save(blob, name) { const a = el('a', { href: URL.createObjectURL(blob), download: name }); a.click(); setTimeout(() => URL.revokeObjectURL(a.href), 30000) }
async function convert(list) {
  const good = list.filter(f => !f.error)
  if (busy || !good.length || !opt.formats.length) return
  busy = true; wait(t.converting); renderBar()
  const all = [], several = good.length > 1
  let failed = null
  for (const f of good) {
    const options = { unit: METRES[f.unit], flat: opt.flat, up: opt.up, hidden: opt.hidden, textures: opt.textures, zip: false }
    if (f.manual?.size) options.only = f.info.nodes.map((n, i) => i).filter(i => f.manual.get(i) ?? (opt.hidden || !f.info.nodes[i].hidden))
    try {
      let out
      if (f.scene) out = await core('convert', { id: f.id, formats: opt.formats, stem: stem(f), options })
      else {
        const data = await f.file.arrayBuffer(), sides = await companions(f, data), textures = pool.size ? await gather(await core('names', { data, sides })) : []
        out = await core('batch', { data, sides, ups, units: units(), textures, formats: opt.formats, stem: stem(f), options })
      }
      all.push(...out.map(o => ({ ...o, name: several ? `${title(f)}/${o.name}` : o.name })))
    } catch (e) { const why = reason(f, e); failed = `${f.name}: ${why}`; if (!f.scene) f.error = why }
  }
  if (all.length === 1) save(new Blob([all[0].data]), all[0].name.split('/').pop())
  else if (all.length) save(zip(all), `${several ? 'MaxLens' : stem(good[0])}.zip`)
  busy = false; wait(); render()
  if (all.length) tell({ event: 'convert', formats: opt.formats })
  if (failed) say(failed)
}
/** Stored (uncompressed) ZIP: meshes and pictures barely shrink and this stays instant. */
function zip(list) {
  const table = zip.table ??= Uint32Array.from({ length: 256 }, (_, n) => { for (let k = 0; k < 8; k++) n = n & 1 ? 0xEDB88320 ^ (n >>> 1) : n >>> 1; return n })
  const parts = [], dir = []; let at = 0
  for (const { name, data } of list) {
    let c = -1; for (let i = 0; i < data.length; i++) c = table[(c ^ data[i]) & 255] ^ (c >>> 8)
    const nb = new TextEncoder().encode(name), h = new DataView(new ArrayBuffer(26))
    h.setUint16(0, 20, true); h.setUint16(2, 0x0800, true); h.setUint16(8, 0x5A21, true); h.setUint32(10, ~c >>> 0, true); h.setUint32(14, data.length, true); h.setUint32(18, data.length, true); h.setUint16(22, nb.length, true)
    parts.push(new Uint8Array([0x50, 0x4B, 3, 4]), h.buffer, nb, data)
    const tail = new DataView(new ArrayBuffer(14)); tail.setUint32(10, at, true)
    dir.push(new Uint8Array([0x50, 0x4B, 1, 2, 20, 0]), h.buffer, tail.buffer, nb)
    at += 30 + nb.length + data.length
  }
  const size = dir.reduce((a, b) => a + b.byteLength, 0), e = new DataView(new ArrayBuffer(22))
  e.setUint32(0, 0x06054B50, true); e.setUint16(8, list.length, true); e.setUint16(10, list.length, true); e.setUint32(12, size, true); e.setUint32(16, at, true)
  return new Blob([...parts, ...dir, e.buffer], { type: 'application/zip' })
}

// ------------------------------------------------------------- interface
const ICON = {
  look: '<circle cx="12" cy="12" r="8"/><path d="M4 12h16M12 4a13 13 0 0 1 0 16M12 4a13 13 0 0 0 0 16"/>', clay: '<circle cx="12" cy="12" r="8"/><path d="M12 4a8 8 0 0 1 0 16z" fill="currentColor"/>',
  wire: '<path d="M12 3l8 5v8l-8 5-8-5V8zM12 3v18M4 8l16 8M20 8L4 16"/>', normals: '<path d="M5 19L12 5l7 14zM12 5v9M12 14l-7 5M12 14l7 5"/>', mesh: '<path d="M4 9h16M4 15h16M9 4v16M15 4v16"/>',
  cut: '<path d="M3 12h18" stroke-dasharray="3 2"/><path d="M6 12v7h12v-7M6 8V5h12v3"/>', frame: '<path d="M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5"/><circle cx="12" cy="12" r="2.5"/>', picture: '<path d="M4 8h3l2-3h6l2 3h3v11H4z"/><circle cx="12" cy="13" r="3.4"/>',
  eye: '<path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z"/><circle cx="12" cy="12" r="2.8"/>', off: '<path d="M4 4l16 16M9.5 6A9 9 0 0 1 12 5.500C18 5.500 21.500 12 21.500 12a16 16 0 0 1-3 3.700M6 8a16 16 0 0 0-3.500 4S6 18.500 12 18.500a9 9 0 0 0 4-1"/>',
}
const icon = k => { const s = el('span', { className: 'ico' }); s.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true">${ICON[k]}</svg>`; return s }
const tool = (k, label, on, act) => { const b = el('button', { title: label, ariaLabel: label, onclick: act, className: on ? 'on' : '' }, icon(k)); b.setAttribute('aria-label', label); if (on !== undefined) b.setAttribute('aria-pressed', !!on); return b }

function render() {
  const has = files.length > 0
  document.documentElement.classList.toggle('empty', !has)
  $('#welcome').hidden = has; $('#add').hidden = !has; $('#bar').hidden = !has; $('#panel').hidden = !active?.scene; $('#tools').hidden = !active?.scene
  document.body.classList.toggle('open', !!active?.scene)
  if (!active?.scene) $('#view').hidden = true
  $('#files').replaceChildren(...files.map(f => {
    const x = el('button', { className: 'x', textContent: '×', onclick: e => { e.stopPropagation(); close(f) } }); x.setAttribute('aria-label', `${t.close} ${f.name}`)
    const o = el('button', { className: 'name', textContent: title(f), title: f.name, onclick: () => open(f) })
    if (f === active) o.setAttribute('aria-current', 'true')
    return el('span', { className: `file${f === active ? ' on' : ''}${f.error ? ' bad' : ''}` }, o, x)
  }))
  let err = $('#error'); err?.remove()
  if (active?.error) $('#stage').append(el('div', { id: 'error' }, el('b', { textContent: active.name }), el('p', { textContent: active.error })))
  if (!active?.scene) $('#brief').hidden = true
  if (active?.scene) { if (simple) { $('#brief').hidden = false; renderBrief(); $('#stage').style.setProperty('--brief', `${$('#brief').offsetHeight}px`) } else { renderTools(); renderPanel() } }
  renderCard(); renderBar(); viewer.resize()
}

function renderTools() {
  const set = (k, v) => () => { style[k] = v; viewer.style(style); renderTools() }
  const views = el('select', { title: t.views, onchange: e => { const v = e.target.value; if (v.startsWith('#')) viewer.through(active.info.nodes[+v.slice(1)]); else if (v) viewer.frame(undefined, v); e.target.value = '' } }, el('option', { value: '', textContent: t.views }), ...['iso', 'front', 'back', 'left', 'right', 'top'].map(k => el('option', { value: k, textContent: t[k] })), ...active.info.nodes.map((n, i) => n.camera ? el('option', { value: `#${i}`, textContent: `◉ ${n.name}` }) : null))
  views.setAttribute('aria-label', t.views)
  const slider = style.cut < 1 ? el('input', { type: 'range', min: 0.02, max: 0.99, step: 0.01, value: style.cut, oninput: e => { style.cut = +e.target.value; viewer.style(style) } }) : null
  slider?.setAttribute('aria-label', t.cut)
  $('#tools').replaceChildren(...['look', 'clay', 'wire', 'normals'].map(k => tool(k, t[k], style.look === k, set('look', k))), el('hr'), tool('mesh', t.mesh, style.mesh, set('mesh', !style.mesh)), tool('cut', t.cut, style.cut < 1, set('cut', style.cut < 1 ? 1 : 0.6)), ...(slider ? [slider] : []), el('hr'), views, tool('frame', t.frame, undefined, () => viewer.frame()), tool('picture', t.picture, undefined, async () => save(await viewer.picture(), `${stem(active)}.png`)))
}

const row = (k, v) => el('div', { className: 'kv' }, el('span', { textContent: k }), v instanceof Node ? v : el('b', { textContent: v }))
const box = (title, ...kids) => el('section', {}, el('h2', { textContent: title }), ...kids)

/** Size, unit, up axis and everything that was not rebuilt. */
function facts(f) {
  const i = f.info, b = viewer.bounds(), s = b ? [b.max.x - b.min.x, b.max.z - b.min.z, b.max.y - b.min.y].map(v => v * METRES[f.unit]) : null
  const [k, u] = !s || Math.max(...s) >= 1 ? [1, 'm'] : Math.max(...s) < 0.02 ? [1000, 'mm'] : [100, 'cm']
  const use = v => { f.unit = v; if (!EXACT.includes(i.format)) { store.set(`unit.${i.format}`, v); files.forEach(x => { if (x.info?.format === i.format) x.unit = v }) } render() }
  const unit = el('select', { onchange: e => use(e.target.value) }, ...Object.entries(t.units).map(([k, n]) => el('option', { value: k, textContent: n, selected: k === f.unit }))); unit.setAttribute('aria-label', t.unit)
  const axis = i.guessUp ? el('select', { onchange: e => { ups[i.format] = +e.target.value; files.forEach(x => { if (x.info?.format === i.format) unload(x) }); open(f) } }, ...['Y', 'Z'].map((x, k) => el('option', { value: k + 1, textContent: x, selected: i.yUp === !k }))) : null; axis?.setAttribute('aria-label', t.fileUp)
  const issues = new Map(); [{ name: '', issues: i.issues }, ...i.nodes].forEach(n => n.issues.forEach(x => { const s = (t.issues[x.code] || (w => w))(x.what); issues.has(s) || issues.set(s, { bad: ['object', 'proxy', 'xref', 'damaged', 'modifier', 'compressed'].includes(x.code), who: [] }); issues.get(s).who.push(n.name) }))
  // Nobody prints a part of several metres: most likely the numbers were millimetres.
  const big = s && loose(i.format) && Math.max(...s) > 2 && opt.formats.some(x => x === 'stl' || x === '3mf')
  const doubt = big ? el('p', { className: 'doubt' }, t.tooBig(`${num(Math.max(...s), { maximumSignificantDigits: 3 })} m`) + ' ', el('button', { textContent: t.useMm, onclick: () => use('mm') })) : null
  return { doubt, size: s ? s.map(x => num(x * k, { maximumSignificantDigits: 4 })).join(' × ') + ` ${u}` : '—', unit, axis, issues, missing: [...i.lacks, ...i.textures.filter((_, k) => !f.have.has(k))], total: i.textures.length + i.needs.length }
}
const addTextures = missing => missing.length ? el('button', { className: 'quiet wide', textContent: t.addTextures, onclick: () => { extras = true; $('#inputDir').click() } }) : null

// The model takes the room that this line leaves, whatever it wraps to.
if (simple) new ResizeObserver(() => $('#stage').style.setProperty('--brief', `${$('#brief').offsetHeight}px`)).observe($('#brief'))

/** One line under the model, in place of the side panel. */
function renderBrief() {
  const x = facts(active), field = (k, v) => el('label', {}, el('span', { textContent: k }), v)
  $('#brief').replaceChildren(field(t.size, el('b', { textContent: x.size })), field(t.unit, x.unit), ...(x.axis ? [field(t.fileUp, x.axis)] : []), ...(x.doubt ? [x.doubt] : []), ...[...x.issues.keys()].slice(0, 2).map(s => el('small', { textContent: s })), ...(x.missing.length ? [addTextures(x.missing)] : []), $('#full'))
}

function renderPanel() {
  const f = active, i = f.info
  $('.tabs').replaceChildren(...['scene', 'objects', 'materials'].map(k => { const b = el('button', { textContent: t[k], role: 'tab', onclick: () => { tab = k; renderPanel() } }); b.setAttribute('aria-selected', tab === k); return b }))
  const body = $('#body'), top = body.dataset.tab === tab ? body.scrollTop : 0; body.dataset.tab = tab
  if (tab === 'scene') {
    const { doubt, size, unit, axis, issues, missing, total } = facts(f), v = parseFloat(i.version)
    const obj = i.nodes.filter(n => n.mesh >= 0)
    body.replaceChildren(
      box(t.scene, ...(i.format === 'max' ? [row(t.saved, v ? `3ds Max ${v >= 9 ? Math.floor(v) + 1998 : Math.floor(v)}` : t.before)] : [row(t.format, i.format === 'fbx' ? `FBX ${i.version}` : i.format === 'gltf' ? 'glTF' : i.format.toUpperCase()), ...(i.by ? [row(t.saved, el('b', { className: 'cut', textContent: i.by, title: i.by }))] : [])]), row(t.size, size), row(t.unit, unit), ...(doubt ? [doubt] : []), ...(axis ? [row(t.fileUp, axis)] : []), row(t.objects, num(obj.length)), row(t.triangles, num(obj.reduce((a, n) => a + i.meshes[n.mesh].tris, 0))), row(t.camlights, `${i.nodes.filter(n => n.camera).length} · ${i.nodes.filter(n => n.light).length}`)),
      ...(total ? [box(t.textures, row(t.found, `${total - missing.length} / ${total}`), ...missing.slice(0, 10).map(m => el('p', { className: 'miss', textContent: m.split(/[\\/]/).pop(), title: m })), missing.length > 10 ? el('p', { className: 'miss', textContent: t.more(missing.length - 10) }) : null, addTextures(missing))] : []),
      box(t.fidelity, ...(issues.size ? [...issues].sort((a, b) => b[1].bad - a[1].bad).map(([s, x]) => el('div', { className: x.bad ? 'issue bad' : 'issue' }, el('b', { textContent: s }), x.who[0] ? el('small', { textContent: x.who.slice(0, 4).join(', ') + (x.who.length > 4 ? `… (${x.who.length})` : '') }) : null)) : [el('p', { className: 'fine', textContent: t.perfect })])))
  } else if (tab === 'objects') {
    const q = body.querySelector('input')?.value ?? '', kids = new Map()
    i.nodes.forEach((n, k) => kids.has(n.parent) ? kids.get(n.parent).push(k) : kids.set(n.parent, [k]))
    const list = el('div', { className: 'nodes' })
    const fill = q => {
      const rows = [], add = (k, d) => { rows.push([k, d]); if (d < 60) (kids.get(k) || []).forEach(c => add(c, d + 1)) }
      if (q) i.nodes.forEach((n, k) => { if (`${n.name} ${n.class}`.toLowerCase().includes(q.toLowerCase())) rows.push([k, 0]) }); else (kids.get(-1) || []).forEach(k => add(k, 0))
      list.replaceChildren(...rows.slice(0, 3000).map(([k, d]) => {
        const n = i.nodes[k], on = isOn(f, k), eye = tool(on ? 'eye' : 'off', `${t.visible}: ${n.name}`, on, e => { e.stopPropagation(); setOn(f, family(f, k), !on) })
        const e = el('div', { className: `node${on ? '' : ' dim'}${picked === k ? ' on' : ''}` }, el('button', { className: 'name', textContent: n.name || '—', title: n.class, onclick: () => select(k), ondblclick: () => viewer.frame(k) }), n.issues.some(x => ['object', 'proxy', 'xref', 'damaged', 'modifier'].includes(x.code)) ? el('i', { textContent: '!' }) : null, eye)
        e.dataset.i = k; e.style.paddingLeft = `${10 + d * 14}px`
        return e
      }))
    }
    const input = el('input', { type: 'search', placeholder: t.search, value: q, oninput: e => fill(e.target.value) }); input.setAttribute('aria-label', t.search)
    fill(q); body.replaceChildren(el('div', { className: 'find' }, input, tool('eye', t.showAll, undefined, () => setOn(f, i.nodes.map((_, k) => k), true))), list)
  } else {
    body.replaceChildren(...i.materials.map((m, k) => {
      const x = f.scene.mats[k], sw = el('span', { className: 'sw' })
      if (x.map?.image) { const c = el('canvas', { width: 40, height: 40 }), g = c.getContext('2d'); g.translate(0, 40); g.scale(1, -1); g.drawImage(x.map.image, 0, 0, 40, 40); sw.append(c) } else sw.style.background = `#${x.color.getHexString()}`
      const w = m.class === 'Wire', d = [w ? t.noMaterial : m.class]; if (m.opacity < 0.99) d.push(`${t.opacity} ${Math.round(m.opacity * 100)} %`)
      return el('div', { className: 'mat' }, sw, el('div', {}, el('b', { textContent: w ? t.wireColor : m.name }), el('small', { textContent: d.join(' · ') })))
    }))
  }
  body.scrollTop = top
}

function renderCard() {
  const c = $('#card'), f = active; c.hidden = picked === undefined || !f?.scene
  if (c.hidden) return
  const n = f.info.nodes[picked], m = f.info.meshes[n.mesh]
  c.replaceChildren(el('b', { textContent: n.name }), el('small', { textContent: [n.class, ...[...n.modifiers].reverse()].join(' + ') }), m ? el('small', { textContent: `${num(m.polys)} ${t.polygons} · ${num(m.tris)} ${t.triangles.toLowerCase()}` }) : null, ...n.issues.map(x => el('small', { className: 'warn', textContent: (t.issues[x.code] || (w => w))(x.what) })),
    el('div', { className: 'row' }, el('button', { textContent: t.frameOne, onclick: () => viewer.frame(picked) }), el('button', { textContent: t.isolate, onclick: () => { const fam = new Set(family(f, picked)), all = f.info.nodes.map((_, k) => k); setOn(f, all.filter(k => !fam.has(k)), false); setOn(f, [...fam], true); viewer.frame() } }), el('button', { textContent: t.hide, onclick: () => { setOn(f, family(f, picked), false); select() } })))
}

function renderBar() {
  $('#formats').replaceChildren(...FORMATS.map(k => { const on = opt.formats.includes(k), b = el('button', { textContent: k.toUpperCase(), title: t.uses[k], onclick: () => { opt.formats = FORMATS.filter(x => x === k ? !on : opt.formats.includes(x)); store.set('formats', opt.formats); render() } }); b.setAttribute('aria-pressed', on); return b }))
  const n = files.filter(f => !f.error).length
  $('#go').textContent = n > 1 ? t.convertAll(n) : t.convert; $('#one').hidden = n < 2 || !active?.scene; $('#one').disabled = busy || !opt.formats.length; $('#go').disabled = busy || !n || !opt.formats.length
  const check = (k, label) => el('label', {}, el('input', { type: 'checkbox', checked: opt[k], onchange: e => { opt[k] = e.target.checked } }), label)
  $('#options .pop').replaceChildren(el('label', { className: 'sel' }, t.up, el('select', { onchange: e => { opt.up = +e.target.value } }, ...[t.upAuto, 'Y', 'Z'].map((x, k) => el('option', { value: k, textContent: x, selected: opt.up === k })))), el('label', { className: 'sel' }, t.flat, el('select', { onchange: e => { opt.flat = +e.target.value } }, ...[[0, t.auto], ...Object.entries(METRES).map(([k, v]) => [v, t.units[k]])].map(([v, n]) => el('option', { value: v, textContent: n, selected: opt.flat === v })))), check('textures', t.withTextures), check('hidden', t.withHidden))
}
$('#go').onclick = () => convert(files)
$('#one').onclick = () => convert([active])
addEventListener('click', e => { const o = $('#options'); if (o.open && !o.contains(e.target)) o.open = false })
addEventListener('keydown', e => {
  if (/INPUT|SELECT/.test(e.target.tagName) || !active?.scene || e.metaKey || e.ctrlKey) return
  if (e.key === 'f') viewer.frame(); else if (e.key === 'Escape') select(); else if (e.key === 'h' && picked !== undefined) { setOn(active, family(active, picked), false); select() }
})
render()
// The camera of maxlens.app, for whoever has no file at hand. Older links say `house`.
if (query.has('sample')) fetch('../camera.glb').then(r => r.ok ? r.blob() : Promise.reject()).then(b => accept([new File([b], 'Camera.glb')])).catch(() => say(t.errors.unknown))
setupApp({ accept, embedded, installButton: $('#install'), updateBox: $('#update') })
if (import.meta.env.DEV) window.maxlens = { accept, convert, files, viewer, style, opt, zip }
