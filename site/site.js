// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

import './count.js'

const $ = s => document.querySelector(s), stage = $('.stage'), html = document.documentElement
const calm = matchMedia('(prefers-reduced-motion: reduce)').matches, small = matchMedia('(max-width: 900px)').matches
let model

// ------------------------------------------------------------- "I have, I need"
const pick = $('.pick')
{
  const words = JSON.parse($('#words').content.textContent), go = $('#go'), use = $('#use')
  const value = n => pick.querySelector(`[name=${n}]:checked`).value, name = f => f === 'max' ? '.max' : f.toUpperCase()
  const update = e => {
    const have = value('have'), before = value('need')
    // Nothing to do from a format to itself.
    for (const i of pick.querySelectorAll('[name=need]')) { i.disabled = i.value === have; if (i.disabled && i.checked) pick.querySelector(`[name=need][value=${have === 'glb' ? 'fbx' : 'glb'}]`).checked = true }
    const need = value('need')
    go.textContent = words.go.replace('{a}', name(have)).replace('{b}', name(need)); go.href = `/app/?lang=${pick.dataset.lang}&to=${need}`; use.textContent = words.uses[need]
    if (e && (e.target.name === 'need' || need !== before)) model?.mode(need)
  }
  pick.addEventListener('change', update); update()
}

// ------------------------------------------------------------- the camera
/** How it stands in each chapter; between two of them it moves with the scroll. x and y: where on the screen, from its centre. */
const SHOTS = small ? [
  { yaw: 0.5, pitch: 0.3, dist: 14.2, explode: 0, cut: 9, x: 0, y: 0.19, lens: 1 },
  { yaw: 0.12, pitch: 0.92, dist: 13.2, explode: 0, cut: 1.262, x: 0, y: -0.17, lens: 0 },
  { yaw: -0.72, pitch: 0.2, dist: 20.5, explode: 1, cut: 9, x: -0.05, y: -0.13, lens: 0 },
  { yaw: 0.5 - 1.9, pitch: 0.34, dist: 17.5, explode: 0, cut: 9, x: 0, y: -0.3, lens: 0 },
] : [
  { yaw: 0.5, pitch: 0.27, dist: 12.4, explode: 0, cut: 9, x: 0.19, y: -0.015, lens: 1 },
  { yaw: 0.12, pitch: 0.88, dist: 12.2, explode: 0, cut: 1.262, x: 0.19, y: 0.02, lens: 0 },
  { yaw: -0.72, pitch: 0.18, dist: 19.4, explode: 1, cut: 9, x: 0.15, y: 0.07, lens: 0 },
  { yaw: 0.5 - 1.9, pitch: 0.32, dist: 14.4, explode: 0, cut: 9, x: 0.245, y: 0.02, lens: 0 },
]
const chapters = [...document.querySelectorAll('.stage .chapter')], ring = $('.ring')
const smooth = t => t * t * (3 - 2 * t)
function shot() {
  // Which chapter is at the middle of the window, with decimals.
  const mid = innerHeight / 2, c = chapters.map(e => { const r = e.getBoundingClientRect(); return r.top + r.height / 2 })
  let k = 0; while (k < c.length - 2 && c[k + 1] < mid) k++
  const raw = Math.min(1, Math.max(0, (mid - c[k]) / (c[k + 1] - c[k]))), f = smooth(Math.min(1, Math.max(0, (raw - 0.12) / 0.76))), a = SHOTS[k], b = SHOTS[k + 1]
  for (const q in a) if (q !== 'lens' && q !== 'cut') model.pose[q] = a[q] + (b[q] - a[q]) * f
  // The blade enters above the camera instead of falling from the sky.
  const roof = 3.1, h = v => v > 5 ? roof : v
  model.pose.cut = f <= 0 && a.cut > 5 || f >= 1 && b.cut > 5 ? 9 : h(a.cut) + (h(b.cut) - h(a.cut)) * f
  radius = Math.min(innerWidth, 1500) * (small ? 0.17 : 0.105) * (a.lens + (b.lens - a.lens) * Math.min(1, raw * 2.4))
  model.pose.lens = radius > 6 ? radius : 0
  chapters.forEach((e, i) => e.classList.toggle('on', Math.abs(k + raw - i) < 0.5))
}
let radius = 0

async function begin() {
  const canvas = $('#model'), A = JSON.parse($('#files').content.textContent)
  try {
    const { start } = await import('./scene.js')
    model = await start(canvas, { model: A.model, light: small ? A.small : A.light }, { calm, small })
  } catch (e) { console.warn('No live 3D here', e); return }
  shot(); Object.assign(model.now, model.pose); html.classList.add('live'); model.enter()
  addEventListener('scroll', () => { shot(); model.run() }, { passive: true }); addEventListener('resize', shot)

  let mine = false
  const L = model.lens, to = { x: L.x, y: L.y }
  addEventListener('pointermove', e => {
    const r = canvas.getBoundingClientRect()
    if (e.pointerType === 'mouse') { model.tilt.x = (e.clientX / innerWidth - 0.5) * 2; model.tilt.y = (e.clientY / innerHeight - 0.5) * 2 }
    if (e.clientY > r.bottom || (e.pointerType !== 'mouse' && !mine && e.target !== canvas)) return
    mine = true; stage.classList.add('used'); to.x = (e.clientX - r.left) / r.width; to.y = (e.clientY - r.top) / r.height
  }, { passive: true })
  // The ring follows the same numbers as the drawing.
  ;(function follow(t) {
    if (canvas.getBoundingClientRect().bottom > 0) {
      if (!mine && !calm) { const s = SHOTS[0]; to.x = 0.5 + s.x + Math.cos(t / 2900) * (small ? 0.2 : 0.11); to.y = 0.5 + s.y + Math.sin(t / 2100) * (small ? 0.07 : 0.12) }
      const k = calm ? 1 : mine ? 0.2 : 0.05; L.x += (to.x - L.x) * k; L.y += (to.y - L.y) * k
      const r = model.now.lens; ring.style.width = `${r * 2}px`; ring.style.opacity = r > 8 ? 1 : 0; ring.style.left = `${L.x * 100}%`; ring.style.top = `${L.y * 100}%`
    }
    requestAnimationFrame(follow)
  })(performance.now())
}
// Words first: the 3D waits until the page can be read.
const able = 'DecompressionStream' in window && (() => { try { return !!document.createElement('canvas').getContext('webgl2') } catch { return false } })()
if (able && !navigator.connection?.saveData) document.readyState === 'complete' ? begin() : addEventListener('load', () => setTimeout(begin, 60), { once: true })
