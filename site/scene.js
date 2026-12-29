// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// The live camera of the front page. The page says how it should look (`pose`), how it should be drawn (`mode`)
// and where the lens is; everything else happens here.
import * as THREE from 'three'
import { RoomEnvironment } from 'three/examples/jsm/environments/RoomEnvironment.js'

const TEAL = 0x7fe0d6, AMBER = 0xf3a94f

/** camera.bin: gzip of a header and byte planes of differences, see tools/pack.py. */
async function unpack(url) {
  const b = await new Response((await fetch(url)).body.pipeThrough(new DecompressionStream('gzip'))).arrayBuffer()
  const [nv, ni, solid, parts] = new Uint32Array(b, 0, 4), size = [...new Float32Array(b, 16, 3)], bytes = new Uint8Array(b)
  const off = new Float32Array(b, 28, parts * 3)
  let at = 28 + parts * 12
  const read = (n, step, T) => {
    const out = new T(n * step), w = T.BYTES_PER_ELEMENT
    for (let c = 0; c < step; c++) { const d = new Uint8Array(n * w); for (let z = 0; z < w; z++) { for (let i = 0; i < n; i++) d[i * w + z] = bytes[at + i]; at += n } const v = new T(d.buffer); let q = 0; for (let i = 0; i < n; i++) { q = (q + v[i]) & (w === 2 ? 0xffff : 0xff); out[i * step + c] = q } }
    return out
  }
  const pos = read(nv, 3, Uint16Array), nrm = new Int8Array(read(nv, 3, Uint8Array).buffer), uv = read(nv, 2, Uint16Array), part = read(nv, 1, Uint16Array), rough = read(nv, 1, Uint8Array), index = read(ni, 1, Uint16Array)
  return { nv, solid, parts, size, off, pos, nrm, uv, part, rough, index }
}

const HEAD = /* glsl */`
uniform float uCut, uPrint, uScan, uPlastic, uLayers, uSolid, uGhost, uFlip, uInk; uniform vec3 uLens;
varying vec3 vAt, vRest; varying float vRough;
`
/** Which pieces of the surface exist right now, and the glow along the edge being worked on. */
const GATE = /* glsl */`
  float inLens = step(distance(gl_FragCoord.xy, uLens.xy), uLens.z);
  float made = step(uScan, vRest.z);
  if (vAt.y > uCut || uFlip * vAt.y < 0.0) discard;
  #ifdef WIRE
    float show = max(inLens, max(1.0 - made, uGhost * step(uPrint, vRest.y)));
    if (show < 0.01) discard;
  #else
    if (inLens * uFlip > 0.5 || made < 0.5 || vRest.y > uPrint || uSolid < 0.5) discard;
  #endif
  float edge = max(max(smoothstep(0.028, 0.0, uCut - vAt.y), smoothstep(0.03, 0.0, uPrint - vRest.y)), smoothstep(0.14, 0.0, abs(vRest.z - uScan)) * step(-3.1, uScan));
`

export async function start(canvas, assets, { calm = false, small = false } = {}) {
  const r = new THREE.WebGLRenderer({ canvas, antialias: !small, alpha: true, powerPreference: 'high-performance' })
  r.toneMapping = THREE.NoToneMapping // the light was baked with its own curve
  let ratio = Math.min(devicePixelRatio || 1, small ? 1.6 : 1.8)
  const scene = new THREE.Scene(), camera = new THREE.PerspectiveCamera(30, 1, 0.1, 60)
  const pm = new THREE.PMREMGenerator(r); scene.environment = pm.fromScene(new RoomEnvironment(), 0.03).texture; scene.environmentIntensity = 0.42; pm.dispose()
  const light = (c, i, x, y, z) => { const l = new THREE.DirectionalLight(c, i); l.position.set(x, y, z); scene.add(l) }
  light(0xffffff, 1.5, 4, 7, 6); light(TEAL, 1.3, -7, 2.4, -3); light(AMBER, 0.9, 6, 1.6, -4)

  const load = (u, srgb) => new Promise((yes, no) => new THREE.TextureLoader().load(u, t => { t.flipY = false; if (srgb) t.colorSpace = THREE.SRGBColorSpace; t.anisotropy = Math.min(8, r.capabilities.getMaxAnisotropy()); yes(t) }, undefined, no))
  const [m, color] = await Promise.all([unpack(assets.model), load(assets.light, true)])

  // ------------------------------------------------------------- geometry
  const L = 6, P = new Float32Array(m.nv * 3), N = new Float32Array(m.nv * 3), U = new Float32Array(m.nv * 2), O = new Float32Array(m.nv * 3), G = new Float32Array(m.nv)
  for (let i = 0; i < m.nv; i++) {
    for (let c = 0; c < 3; c++) { P[i * 3 + c] = m.pos[i * 3 + c] / 65535 * L - (c === 1 ? 0 : m.size[c] * L / 2); N[i * 3 + c] = m.nrm[i * 3 + c] / 127; O[i * 3 + c] = m.off[m.part[i] * 3 + c] * L }
    U[i * 2] = m.uv[i * 2] / 65535; U[i * 2 + 1] = 1 - m.uv[i * 2 + 1] / 65535; G[i] = m.rough[i] / 255
  }
  const top = m.size[1] * L
  const at = (a, n) => new THREE.BufferAttribute(a, n)
  const geo = (from, to) => { const g = new THREE.BufferGeometry(); g.setAttribute('position', at(P, 3)); g.setAttribute('normal', at(N, 3)); g.setAttribute('uv', at(U, 2)); g.setAttribute('aOff', at(O, 3)); g.setAttribute('aRough', at(G, 1)); if (to) g.setIndex(at(m.index.slice(from, to), 1)); g.boundingSphere = new THREE.Sphere(new THREE.Vector3(0, 1.4, 0), 12); return g }
  /** Points spread evenly over the surface, as a scanner would leave them. */
  function scatter(n) {
    const sum = new Float32Array(m.solid / 3), a = new THREE.Vector3(), b = new THREE.Vector3(), c = new THREE.Vector3(); let all = 0
    for (let t = 0; t < sum.length; t++) { a.fromArray(P, m.index[t * 3] * 3); b.fromArray(P, m.index[t * 3 + 1] * 3).sub(a); c.fromArray(P, m.index[t * 3 + 2] * 3).sub(a); sum[t] = all += b.cross(c).length() }
    const p = new Float32Array(n * 3), u = new Float32Array(n * 2), o = new Float32Array(n * 3)
    for (let i = 0; i < n; i++) {
      const w = Math.random() * all; let lo = 0, hi = sum.length - 1; while (lo < hi) { const q = (lo + hi) >> 1; if (sum[q] < w) lo = q + 1; else hi = q }
      let r1 = Math.random(), r2 = Math.random(); if (r1 + r2 > 1) { r1 = 1 - r1; r2 = 1 - r2 } const k = [1 - r1 - r2, r1, r2]
      for (let j = 0; j < 3; j++) { const v = m.index[lo * 3 + j]; for (let q = 0; q < 3; q++) { p[i * 3 + q] += P[v * 3 + q] * k[j]; o[i * 3 + q] = O[v * 3 + q] } u[i * 2] += U[v * 2] * k[j]; u[i * 2 + 1] += U[v * 2 + 1] * k[j] }
    }
    const g = new THREE.BufferGeometry(); g.setAttribute('position', at(p, 3)); g.setAttribute('uv', at(u, 2)); g.setAttribute('aOff', at(o, 3)); g.boundingSphere = new THREE.Sphere(new THREE.Vector3(), 20); return g
  }
  const body = geo(0, m.solid), glass = geo(m.solid, m.index.length), cloud = scatter(small ? 45000 : 110000), wires = geo()
  // Edges where the surface turns: the drawing of the camera, without the diagonals of its flat faces. The facets of a round piece are not edges either.
  {
    const key = i => `${m.pos[i * 3]},${m.pos[i * 3 + 1]},${m.pos[i * 3 + 2]},${m.part[i]}`, id = new Map(), w = Array.from({ length: m.nv }, (_, i) => { const k = key(i); if (!id.has(k)) id.set(k, i); return id.get(k) })
    const face = new Map(), a = new THREE.Vector3(), b = new THREE.Vector3(), c = new THREE.Vector3(), l = []
    for (let i = 0; i < m.index.length; i += 3) {
      const t = [0, 1, 2].map(k => m.index[i + k]); a.fromArray(P, t[0] * 3); b.fromArray(P, t[1] * 3).sub(a); c.fromArray(P, t[2] * 3).sub(a); const n = b.clone().cross(c).normalize()
      for (let k = 0; k < 3; k++) { const x = w[t[k]], y = w[t[(k + 1) % 3]], q = x < y ? x * 65536 + y : y * 65536 + x, o = face.get(q); if (o === undefined) face.set(q, n); else if (o) { if (o.dot(n) < 0.97) l.push(x, y); face.set(q, null) } }
    }
    for (const [q, n] of face) if (n) l.push(Math.floor(q / 65536), q % 65536)
    wires.setIndex(at(new Uint16Array(l), 1))
  }

  // ------------------------------------------------------------- materials
  const u = { uExplode: { value: 0 }, uCut: { value: 9 }, uPrint: { value: 9 }, uScan: { value: calm ? -9 : 3.4 }, uPlastic: { value: 0 }, uLayers: { value: 0 }, uSolid: { value: 1 }, uGhost: { value: 0 }, uInk: { value: small ? 0.34 : 0.6 }, uLens: { value: new THREE.Vector3(0, 0, 0) }, uTone: { value: new THREE.Color(0xaeb7ba) } }
  const wear = (mat, { wire = false, mirror = false } = {}) => {
    if (wire) mat.defines = { ...mat.defines, WIRE: 1 }
    mat.onBeforeCompile = s => {
      Object.assign(s.uniforms, u, { uFlip: { value: mirror ? -1 : 1 }, uBaked: { value: mat.transparent && !mirror ? 0 : 1 } })
      s.vertexShader = s.vertexShader.replace('#include <common>', '#include <common>\nattribute vec3 aOff; attribute float aRough; uniform float uExplode; varying vec3 vAt, vRest; varying float vRough;').replace('#include <begin_vertex>', '#include <begin_vertex>\nvRest = transformed; transformed += aOff * uExplode; vAt = transformed; vRough = aRough;')
      s.fragmentShader = s.fragmentShader.replace('#include <common>', `#include <common>\n${HEAD}\nuniform vec3 uTone; uniform float uBaked;`).replace(/#include <clipping_planes_fragment>/, `#include <clipping_planes_fragment>\n${GATE.replace('uFlip * vAt.y < 0.0', 'false').replace('inLens * uFlip > 0.5', mirror ? 'false' : 'inLens > 0.5')}`)
        .replace('#include <color_fragment>', `#include <color_fragment>
          #ifndef WIRE
          float layer = 0.5 + 0.5 * sin(vRest.y * 170.0);
          // The finish says how rough it is and, above one half, that it is metal: that one shines with the tint of its light.
          float metal = step(0.5, vRough) * (1.0 - uPlastic) * uBaked, finish = (vRough - 0.5 * step(0.5, vRough)) / 0.49;
          vec3 baked = diffuseColor.rgb; float most = max(max(baked.r, baked.g), max(baked.b, 0.02));
          diffuseColor.rgb = mix(uTone * uPlastic, mix(vec3(1.0), baked / most, 0.55) * (0.5 + 1.3 * min(1.0, most * 1.6)), metal);
          if (uBaked < 0.5) diffuseColor.rgb = diffuse;
          baked = mix(baked, min(baked * 0.38, vec3(0.3)), metal);
          // Seen from behind, a surface is the section of something solid.
          if (!gl_FrontFacing && uBaked > 0.5) { baked = vec3(0.012, 0.05, 0.055); metal = 0.0; diffuseColor.rgb = vec3(0.0); }
          #endif`)
        .replace('#include <roughnessmap_fragment>', '#include <roughnessmap_fragment>\nroughnessFactor = max(finish, uPlastic * 0.7);\n#ifndef WIRE\n if (!gl_FrontFacing && uBaked > 0.5) roughnessFactor = 1.0;\n#endif')
        .replace('#include <metalnessmap_fragment>', 'float metalnessFactor = metal;')
        .replace('#include <emissivemap_fragment>', '#include <emissivemap_fragment>\n#ifndef WIRE\ntotalEmissiveRadiance = baked * (1.0 - uPlastic) * uBaked;\n#endif')
        .replace('#include <opaque_fragment>', `
          #ifdef WIRE
          outgoingLight = mix(vec3(0.16, 0.62, 0.6), vec3(1.0, 0.62, 0.22), edge * 0.8); diffuseColor.a = inLens > 0.5 ? uInk : (made < 0.5 ? 0.6 : 0.16);
          #else
          outgoingLight *= 1.0 - uLayers * 0.26 * layer;
          outgoingLight += vec3(1.0, 0.56, 0.18) * edge * 1.5;
          #endif
          #include <opaque_fragment>${mirror ? '\ngl_FragColor.a *= 0.2 * smoothstep(0.5, 0.0, vAt.y);' : ''}`)
    }
    mat.customProgramCacheKey = () => `${wire}${mirror}${mat.type}`
    return mat
  }
  const paint = o => new THREE.MeshStandardMaterial({ map: color, metalness: 0, roughness: 1, side: THREE.DoubleSide, envMapIntensity: 0.8, ...o })
  const model = new THREE.Group(); scene.add(model)
  const panes = new THREE.Mesh(glass, wear(new THREE.MeshStandardMaterial({ color: 0x5fb8b4, metalness: 0, transparent: true, opacity: 0.16, side: THREE.DoubleSide, depthWrite: false, envMapIntensity: 2.4 }))); panes.renderOrder = 2
  model.add(new THREE.Mesh(body, wear(paint())), panes)
  const lines = new THREE.LineSegments(wires, wear(new THREE.MeshBasicMaterial({ transparent: true, depthWrite: false }), { wire: true })); lines.renderOrder = 3; model.add(lines)

  const dots = new THREE.Points(cloud, new THREE.ShaderMaterial({ transparent: true, uniforms: { ...u, uMap: { value: color }, uAmount: { value: 0 }, uSize: { value: 2 }, uTime: { value: 0 } },
    vertexShader: 'attribute vec3 aOff; uniform float uAmount, uSize, uTime, uExplode; uniform sampler2D uMap; varying vec3 vC; float h(vec3 p){return fract(sin(dot(p,vec3(12.9,78.2,37.7)))*43758.5);} void main(){ vec3 p = position + aOff * uExplode; float a = h(position); p += (vec3(h(p.yzx), a, h(p.zxy)) - 0.5) * vec3(9.0, 6.0, 9.0) * pow(1.0 - uAmount, 2.0); p.y += 0.012 * sin(uTime * 2.0 + a * 40.0); vC = pow(texture2D(uMap, uv).rgb, vec3(0.8)) * 1.3 + 0.03; vec4 q = modelViewMatrix * vec4(p, 1.0); gl_Position = projectionMatrix * q; gl_PointSize = uSize * (0.6 + a * 0.8) * 11.0 / -q.z; }',
    fragmentShader: 'uniform float uAmount; varying vec3 vC; void main(){ float d = length(gl_PointCoord - 0.5); if (d > 0.5 || uAmount < 0.01) discard; gl_FragColor = vec4(vC, uAmount); #include <colorspace_fragment>\n}'.replace('; #include', ';\n#include') }))
  dots.visible = false; model.add(dots)

  // A wet floor: the camera upside down, faint, and a soft shadow with a grid that fades away.
  if (!small) { const ghost = new THREE.Group(); ghost.scale.y = -1; ghost.position.y = -0.012; ghost.add(new THREE.Mesh(body, wear(paint({ transparent: true }), { mirror: true }))); model.add(ghost) }
  const floor = new THREE.Mesh(new THREE.CircleGeometry(14, 64), new THREE.ShaderMaterial({ transparent: true, depthWrite: false, uniforms: { uShade: { value: 1 } },
    vertexShader: 'varying vec2 p; void main(){ p = position.xy; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }',
    fragmentShader: 'varying vec2 p; uniform float uShade; void main(){ vec2 g = abs(fract(p * 1.25 - 0.5) - 0.5) / fwidth(p * 1.25); float l = 1.0 - min(min(g.x, g.y), 1.0), d = length(p); float s = exp(-pow(length(p / vec2(3.25, 2.35)), 4.0)) * 0.62 * uShade; vec3 c = mix(vec3(0.0), vec3(0.45, 0.85, 0.82), l); float a = max(s, l * 0.17 * smoothstep(11.0, 2.5, d)); gl_FragColor = vec4(c * (1.0 - s), a); }' }))
  floor.rotation.x = -Math.PI / 2; floor.position.y = -0.006; model.add(floor)

  // ------------------------------------------------------------- state
  const pose = { yaw: 0.62, pitch: 0.42, dist: 14, explode: 0, cut: 9, x: 0.2, y: 0, lens: 0 }, now = { ...pose }
  const look = { plastic: 0, layers: 0, points: 0, ghost: 0 }, lens = { x: 0.66, y: 0.55 }, tilt = { x: 0, y: 0 }
  let W = 1, H = 1, running = false, visible = true, last = 0, slow = 0, job = null
  const size = () => { const b = canvas.getBoundingClientRect(); W = Math.max(1, b.width); H = Math.max(1, b.height); r.setPixelRatio(ratio); r.setSize(W, H, false); camera.aspect = W / H; dots.material.uniforms.uSize.value = ratio * (small ? 1.25 : 1.6); draw() }
  const ease = t => 1 - Math.pow(1 - t, 3)
  function draw(t = performance.now()) {
    const idle = calm ? 0 : Math.sin(t / 4200) * 0.07, wide = Math.min(1, (W / H / 1.7) ** 1.6)
    const yaw = now.yaw + idle + tilt.x * 0.12, pitch = now.pitch + tilt.y * 0.05, d = now.dist / Math.max(0.52, wide)
    camera.position.set(Math.sin(yaw) * Math.cos(pitch) * d, 1.35 + Math.sin(pitch) * d, Math.cos(yaw) * Math.cos(pitch) * d); camera.lookAt(0, 1.35 + now.explode * 1.5, 0)
    camera.setViewOffset(W, H, -now.x * W, -now.y * H, W, H)
    u.uExplode.value = now.explode; u.uCut.value = now.cut; u.uPlastic.value = look.plastic; u.uLayers.value = look.layers; u.uGhost.value = look.ghost
    u.uSolid.value = look.points > 0.5 ? 0 : 1; dots.visible = look.points > 0.01; dots.material.uniforms.uAmount.value = look.points; dots.material.uniforms.uTime.value = calm ? 0 : t / 1000; lines.visible = look.points < 0.5; floor.material.uniforms.uShade.value = 1 - now.explode * 0.55
    u.uLens.value.set(lens.x * W * ratio, (1 - lens.y) * H * ratio, now.lens * ratio)
    r.render(scene, camera)
  }
  function step(t) {
    if (!visible || document.hidden) { running = false; return }
    const dt = Math.min(0.05, (t - last) / 1000 || 0.016); last = t
    const k = calm ? 1 : 1 - Math.exp(-dt * 5.5)
    for (const q in pose) now[q] += (pose[q] - now[q]) * k
    if (job) { const p = Math.min(1, (t - job.t) / job.ms); job.f(ease(p), p); if (p === 1) job = null }
    draw(t)
    // Give up sharpness before giving up smoothness.
    slow = slow * 0.95 + dt * 0.05; if (slow > 0.03 && ratio > 1 && t > 6000) { ratio = Math.max(1, ratio - 0.3); slow = 0.016; size() }
    requestAnimationFrame(step)
  }
  const run = () => { if (!running && visible) { running = true; last = performance.now(); requestAnimationFrame(step) } }
  const play = (ms, f) => { job?.f(1, 1); if (calm) f(1, 1); else job = { t: performance.now(), ms, f }; run() }

  new ResizeObserver(size).observe(canvas)
  new IntersectionObserver(([e]) => { visible = e.isIntersecting; run() }).observe(canvas)
  document.addEventListener('visibilitychange', run)
  canvas.addEventListener('webglcontextlost', () => { document.documentElement.classList.remove('live') })
  size()

  return {
    pose, now, lens, tilt, run,
    /** First the drawing, then the finished camera, from front to back. */
    enter: () => play(2600, p => { u.uScan.value = 3.4 - p * 7 }),
    /** How each format keeps the camera. */
    mode(f) {
      const print = f === 'stl' || f === '3mf', points = f === 'ply', bare = f === 'obj', was = look.points
      if (print) play(2400, (e, p) => { look.points = p < 0.05 ? was : 0; look.plastic = f === 'stl' ? 1 : 0; look.layers = 1; look.ghost = p < 1 ? 1 : 0; u.uPrint.value = p < 1 ? p * top * 1.02 : 9; u.uScan.value = -9 })
      else if (points) play(1500, e => { look.points = Math.max(0.02, e); look.layers = look.plastic = look.ghost = 0; u.uPrint.value = 9; if (e > 0.02) u.uSolid.value = 0 })
      else play(1700, e => { look.points = 0; look.layers = look.ghost = 0; look.plastic = bare ? 1 : 0; u.uPrint.value = 9; u.uScan.value = 3.4 - e * 7 })
    },
  }
}
