// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

import * as THREE from 'three'
import { OrbitControls } from 'three/addons/controls/OrbitControls.js'

export const DIRS = { iso: [0.75, 0.55, 1], front: [0, 0, 1], back: [0, 0, -1], left: [-1, 0, 0], right: [1, 0, 0], top: [0, 1, 0.0001] }

export class Viewer {
  constructor(canvas, onPick) {
    this.canvas = canvas
    this.covered = () => 0
    this.r = new THREE.WebGLRenderer({ canvas, antialias: true, alpha: true, preserveDrawingBuffer: false })
    this.r.toneMapping = THREE.NoToneMapping
    this.r.localClippingEnabled = true
    this.scene = new THREE.Scene()
    this.camera = new THREE.PerspectiveCamera(38, 1, 0.01, 1000)
    this.controls = new OrbitControls(this.camera, canvas)
    this.controls.enableDamping = true
    this.controls.addEventListener('change', () => this.draw())
    this.scene.environment = this.studio()
    this.scene.environmentIntensity = 1.05
    const key = new THREE.DirectionalLight(0xffffff, 0.9); key.position.set(-0.6, 1, 0.8); this.camera.add(key); this.scene.add(this.camera)
    this.plane = new THREE.Plane(new THREE.Vector3(0, -1, 0), 0)
    this.box = new THREE.Box3Helper(new THREE.Box3(), 0xf0a24a); this.box.material.depthTest = false; this.box.visible = false; this.box.renderOrder = 9; this.scene.add(this.box)
    let down
    canvas.addEventListener('pointerdown', e => { down = [e.clientX, e.clientY] })
    canvas.addEventListener('pointerup', e => { if (down && Math.hypot(e.clientX - down[0], e.clientY - down[1]) < 4) onPick(this.pick(e)) })
    new ResizeObserver(() => this.resize()).observe(canvas)
  }
  studio() {
    const c = document.createElement('canvas'); c.width = 512; c.height = 256
    const g = c.getContext('2d'), l = g.createLinearGradient(0, 0, 0, 256)
    l.addColorStop(0, '#eee'); l.addColorStop(0.5, '#9e9e9e'); l.addColorStop(1, '#575757'); g.fillStyle = l; g.fillRect(0, 0, 512, 256)
    g.shadowColor = '#fff'; g.shadowBlur = 26; g.fillStyle = '#fff'; g.fillRect(70, 44, 90, 62); g.fillRect(330, 41, 54, 80)
    const t = new THREE.CanvasTexture(c); t.mapping = THREE.EquirectangularReflectionMapping; t.colorSpace = THREE.SRGBColorSpace
    const p = new THREE.PMREMGenerator(this.r), e = p.fromEquirectangular(t).texture
    t.dispose(); p.dispose()
    return e
  }
  resize() {
    const w = this.canvas.clientWidth, h = this.canvas.clientHeight
    if (!w || !h) return
    this.r.setPixelRatio(Math.min(devicePixelRatio, 2)); this.r.setSize(w, h, false)
    const free = h - Math.min(this.covered(), h * 0.35) // the model is framed above the toolbar, the scene still fills the canvas
    this.camera.setViewOffset(w, free, 0, 0, w, h); this.draw()
  }
  draw() {
    if (this.queued) return
    this.queued = true
    requestAnimationFrame(() => { this.queued = false; this.controls.update(); this.r.render(this.scene, this.camera) })
  }

  build(info, meshes) {
    const root = new THREE.Group(); root.rotation.x = -Math.PI / 2
    const mats = info.materials.map(() => new THREE.MeshStandardMaterial({ side: THREE.DoubleSide, vertexColors: info.colors }))
    const geos = meshes.map((m, i) => {
      const g = new THREE.BufferGeometry()
      g.setAttribute('position', new THREE.BufferAttribute(m.pos, 3)); g.setAttribute('normal', new THREE.BufferAttribute(m.nrm, 3))
      if (m.uv.length) g.setAttribute('uv', new THREE.BufferAttribute(m.uv, 2))
      if (info.colors) g.setAttribute('color', new THREE.BufferAttribute(m.col.length ? m.col : new Float32Array(m.pos.length).fill(1), 3))
      const all = new Uint32Array(m.groups.reduce((a, x) => a + x.length, 0)); let o = 0
      m.groups.forEach((x, k) => { all.set(x, o); g.addGroup(o, x.length, k); o += x.length })
      g.setIndex(new THREE.BufferAttribute(all, 1))
      g.boundingBox = new THREE.Box3(new THREE.Vector3(...info.meshes[i].min), new THREE.Vector3(...info.meshes[i].max))
      g.computeBoundingSphere()
      return g
    })
    const nodes = info.nodes.map((n, i) => {
      if (n.mesh < 0) return null
      const o = new THREE.Mesh(geos[n.mesh], info.meshes[n.mesh].mats.map(k => mats[k]))
      o.matrixAutoUpdate = false; o.matrix.fromArray(n.world); o.userData.i = i; o.visible = !n.hidden
      root.add(o)
      return o
    })
    root.updateMatrixWorld(true)
    return { root, mats, nodes, geos, tex: [], info }
  }

  async paint(s, looks) {
    s.tex.forEach(t => t.dispose()); s.tex = []
    const cache = new Map()
    const image = async (bytes, ref, srgb) => {
      if (!bytes) return null
      const key = `${bytes.length}:${ref?.tex}:${srgb}:${ref?.mirror}:${ref?.wrap}`
      if (cache.has(key)) return cache.get(key)
      const p = (async () => {
        try {
          const b = await createImageBitmap(new Blob([bytes]), { imageOrientation: 'flipY', premultiplyAlpha: 'none', colorSpaceConversion: 'none' })
          const t = new THREE.Texture(b); t.flipY = false
          t.colorSpace = srgb ? THREE.SRGBColorSpace : THREE.NoColorSpace
          const w = k => ref?.mirror[k] ? THREE.MirroredRepeatWrapping : ref?.wrap[k] === false ? THREE.ClampToEdgeWrapping : THREE.RepeatWrapping
          t.wrapS = w(0); t.wrapT = w(1); t.anisotropy = 8; t.needsUpdate = true; s.tex.push(t)
          return t
        } catch { return null }
      })()
      cache.set(key, p)
      return p
    }
    await Promise.all(looks.map(async (l, i) => {
      const m = s.info.materials[i], x = s.mats[i]
      x.color.setRGB(...l.color, THREE.LinearSRGBColorSpace)
      x.map = await image(l.base, m.base || m.alpha, true)
      x.normalMap = await image(l.normal, m.normal || m.bump, false)
      const orm = await image(l.orm, m.rough || m.metal, false)
      x.roughnessMap = m.rough ? orm : null; x.metalnessMap = m.metal ? orm : null
      x.roughness = x.roughnessMap ? 1 : m.roughness; x.metalness = x.metalnessMap ? 1 : m.metallic
      x.emissiveMap = await image(l.glow, m.glow, true)
      x.emissive.setRGB(...(m.glow && !x.emissiveMap ? [0, 0, 0] : m.emissive), THREE.LinearSRGBColorSpace)
      x.opacity = m.opacity; x.transparent = m.opacity < 0.999 || l.alpha; x.depthWrite = m.opacity > 0.5; x.alphaTest = l.alpha ? 0.02 : 0
      x.needsUpdate = true
    }))
    this.draw()
  }

  show(s) {
    if (this.current) this.scene.remove(this.current.root)
    this.current = s; this.scene.add(s.root)
    this.full = this.bounds(); this.box.visible = false
    this.frame(); this.resize()
  }
  dispose(s) { this.scene.remove(s.root); s.geos.forEach(g => g.dispose()); s.mats.forEach(m => m.dispose()); s.tex.forEach(t => t.dispose()); if (this.current === s) this.current = null; this.draw() }

  style({ look, mesh, cut }) {
    const s = this.current; if (!s) return
    this.scene.overrideMaterial = null
    const over = look === 'clay' ? (this.clay ??= new THREE.MeshStandardMaterial({ color: 0xd8d4cc, roughness: 0.75, side: THREE.DoubleSide })) : look === 'normals' ? (this.nrm ??= new THREE.MeshNormalMaterial({ side: THREE.DoubleSide })) : look === 'wire' ? (this.wir ??= new THREE.MeshBasicMaterial({ color: 0x4fb3b0, wireframe: true })) : null
    const planes = cut < 1 && this.full ? [this.plane] : []
    if (planes.length) this.plane.constant = this.full.min.y + (this.full.max.y - this.full.min.y) * cut
    for (const m of [...s.mats, over].filter(Boolean)) { if ((m.clippingPlanes?.length || 0) !== planes.length) m.needsUpdate = true; m.clippingPlanes = planes }
    this.lines ??= new THREE.MeshBasicMaterial({ color: 0x000000, wireframe: true, transparent: true, opacity: 0.28 })
    this.lines.clippingPlanes = planes
    s.root.children.filter(c => c.userData.line).forEach(c => s.root.remove(c))
    for (const n of s.nodes) if (n) {
      n.material = over ? s.info.meshes[s.info.nodes[n.userData.i].mesh].mats.map(() => over) : s.info.meshes[s.info.nodes[n.userData.i].mesh].mats.map(k => s.mats[k])
      if (mesh && n.visible) { const l = new THREE.Mesh(n.geometry, this.lines); l.matrixAutoUpdate = false; l.matrix.copy(n.matrix); l.userData.line = true; s.root.add(l) }
    }
    s.root.updateMatrixWorld(true)
    this.draw()
  }

  bounds(i) {
    const b = new THREE.Box3(), t = new THREE.Box3(), s = this.current // the scene is Z up, the view Y up
    s?.nodes.forEach((n, k) => { if (n && (i === undefined ? n.visible : k === i)) { const [x, y, z, X, Y, Z] = s.info.nodes[k].box; t.min.set(x, z, -Y); t.max.set(X, Z, -y); b.union(t) } })
    return b.isEmpty() ? null : b
  }
  frame(i, dir) {
    const b = this.bounds(i); if (!b) return
    const c = b.getCenter(new THREE.Vector3()), h = b.getSize(new THREE.Vector3()).multiplyScalar(0.5)
    this.camera.fov = 38
    const flat = h.z < 0.2 * Math.max(h.x, h.y)
    const z = new THREE.Vector3(...(dir ? DIRS[dir] : flat ? [0.35, 0.22, 1] : DIRS.iso)).normalize()
    if (i !== undefined) z.copy(this.camera.position).sub(this.controls.target).normalize()
    const x = new THREE.Vector3(0, 1, 0).cross(z).normalize(), y = z.clone().cross(x), t = Math.tan(this.camera.fov * Math.PI / 360)
    let d = 0
    for (let k = 0; k < 8; k++) { const p = new THREE.Vector3(k & 1 ? h.x : -h.x, k & 2 ? h.y : -h.y, k & 4 ? h.z : -h.z); d = Math.max(d, p.dot(z) + Math.abs(p.dot(y)) / t, p.dot(z) + Math.abs(p.dot(x)) / (t * this.camera.aspect)) }
    const R = h.length() || 1
    this.camera.position.copy(c).addScaledVector(z, d * 1.15); this.controls.target.copy(c)
    this.camera.near = R / 500; this.camera.far = R * 60; this.camera.updateProjectionMatrix()
    this.controls.update(); this.draw()
  }
  through(n) {
    const m = new THREE.Matrix4().makeRotationX(-Math.PI / 2).multiply(new THREE.Matrix4().fromArray(n.world))
    const p = new THREE.Vector3().setFromMatrixPosition(m), f = new THREE.Vector3(0, 0, -1).transformDirection(m)
    this.camera.fov = 2 * Math.atan(Math.tan(n.camera.hfov / 2) / this.camera.aspect) * 180 / Math.PI
    this.camera.position.copy(p); this.controls.target.copy(p).addScaledVector(f, Math.max(n.camera.distance, 1e-3))
    this.camera.updateProjectionMatrix(); this.controls.update(); this.draw()
  }
  pick(e) {
    const r = this.canvas.getBoundingClientRect(), c = new THREE.Raycaster()
    c.setFromCamera(new THREE.Vector2((e.clientX - r.left) / r.width * 2 - 1, 1 - (e.clientY - r.top) / r.height * 2), this.camera)
    const cut = this.lines?.clippingPlanes?.length ? this.plane : null
    return c.intersectObjects(this.current?.nodes.filter(n => n?.visible) ?? [], false).find(h => !cut || cut.distanceToPoint(h.point) >= 0)?.object.userData.i
  }
  select(i) { const b = i === undefined ? null : this.bounds(i); this.box.visible = !!b; if (b) this.box.box.copy(b); this.draw() }
  picture() {
    return new Promise(done => { this.r.render(this.scene, this.camera); this.canvas.toBlob(done, 'image/png') })
  }
}
