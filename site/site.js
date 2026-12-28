// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// ------------------------------------------------------------- the lens
const lens = document.querySelector('.lens')
if (lens) {
  const mesh = lens.querySelector('.mesh'), calm = matchMedia('(prefers-reduced-motion: reduce)')
  let x = 0.33, y = 0.62, tx = x, ty = y, mine = false, seen = true, frame = 0
  const put = () => { lens.style.setProperty('--x', `${(x * 100).toFixed(2)}%`); lens.style.setProperty('--y', `${(y * 100).toFixed(2)}%`) }
  const step = now => {
    frame = 0
    // Until someone takes it, it wanders slowly over the car.
    if (!mine) { const a = now / 5200; tx = 0.5 + 0.27 * Math.cos(a); ty = 0.52 + 0.13 * Math.sin(a * 1.7) }
    x += (tx - x) * (mine ? 0.22 : 0.04); y += (ty - y) * (mine ? 0.22 : 0.04)
    put()
    if (seen && (!mine || Math.abs(tx - x) + Math.abs(ty - y) > 0.0004)) run()
  }
  const run = () => { frame ||= requestAnimationFrame(step) }
  const move = e => { const r = lens.getBoundingClientRect(); mine = true; lens.classList.add('used'); tx = Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)); ty = Math.min(1, Math.max(0, (e.clientY - r.top) / r.height)); if (calm.matches) { x = tx; y = ty; put() } else run() }
  lens.addEventListener('pointermove', move)
  lens.addEventListener('pointerdown', move)
  put()
  const start = () => {
    mesh.onload = () => { lens.classList.add('ready'); if (!calm.matches) run() }
    mesh.srcset = mesh.dataset.srcset; mesh.src = mesh.dataset.src
  }
  // The second picture waits until the page has settled.
  document.readyState === 'complete' ? start() : addEventListener('load', start, { once: true })
  new IntersectionObserver(([e]) => { seen = e.isIntersecting; if (seen && !mine && !calm.matches && lens.classList.contains('ready')) run() }).observe(lens)
}

// ------------------------------------------------------------- "I have, I need"
const pick = document.querySelector('.pick')
if (pick) {
  const words = JSON.parse(document.querySelector('#words').content.textContent), go = document.querySelector('#go'), use = document.querySelector('#use')
  const value = n => pick.querySelector(`[name=${n}]:checked`).value, name = f => f === 'max' ? '.max' : f.toUpperCase()
  const update = () => {
    const have = value('have')
    // Nothing to do from a format to itself.
    for (const i of pick.querySelectorAll('[name=need]')) { i.disabled = i.value === have; if (i.disabled && i.checked) pick.querySelector(`[name=need][value=${have === 'glb' ? 'fbx' : 'glb'}]`).checked = true }
    const need = value('need')
    go.textContent = words.go.replace('{a}', name(have)).replace('{b}', name(need)); go.href = `/app/?lang=${pick.dataset.lang}&to=${need}`; use.textContent = words.uses[need]
  }
  pick.addEventListener('change', update); update()
}
