// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// Runs the core away from the page. Every file gets its own WebAssembly instance,
// so one damaged scene can never affect another and its memory is released whole.
import wasmUrl from './maxcore.wasm?url'

// Loaded once the page has settled, or straight away when the first file arrives.
let compiled
const engine = () => (compiled ??= fetch(wasmUrl).then(r => r.arrayBuffer()).then(b => WebAssembly.compile(b)).catch(e => { compiled = undefined; throw e }))
setTimeout(() => engine().catch(() => {}), 1500)
const docs = new Map()
const enc = new TextEncoder(), dec = new TextDecoder()

class Doc {
  constructor(instance) { this.x = instance.exports; this.n = this.x.ml_alloc(8) }
  get u8() { return new Uint8Array(this.x.memory.buffer) }
  put(bytes) { const p = this.x.ml_alloc(bytes.length); this.u8.set(bytes, p); return p }
  free(p, n) { this.x.ml_dealloc(p, n) }
  len() { return new DataView(this.x.memory.buffer).getUint32(this.n, true) }
  bytes(p, size = 1) { const n = this.len() * size; return p ? this.u8.slice(p, p + n) : new Uint8Array(0) }
  open(data) {
    const p = this.put(data)
    this.d = this.x.ml_open(p, data.length, this.n)
    this.free(p, data.length)
    if (!this.d) throw ['', 'notMax', 'damaged', 'empty'][this.len()] || 'damaged'
    this.info = JSON.parse(dec.decode(this.bytes(this.x.ml_json(this.d, this.n))))
  }
  meshes() {
    return this.info.meshes.map((m, i) => {
      const a = k => new Float32Array(this.bytes(this.x.ml_attr(this.d, i, k, this.n), 4).buffer)
      return { pos: a(0), nrm: a(1), uv: a(2), groups: m.mats.map((_, g) => new Uint32Array(this.bytes(this.x.ml_index(this.d, i, g, this.n), 4).buffer)) }
    })
  }
  texture(i, data) { const p = this.put(data); this.x.ml_set_texture(this.d, i, p, data.length); this.free(p, data.length) }
  looks() {
    return this.info.materials.map((_, i) => {
      const [base, normal, orm, glow] = [0, 1, 2, 3].map(s => { const b = this.bytes(this.x.ml_image(this.d, i, s, this.n)); return b.length ? b : null })
      const p = this.x.ml_alloc(16); this.x.ml_factor(this.d, i, p)
      const c = [...new Float32Array(this.u8.slice(p, p + 16).buffer)]; this.free(p, 16)
      return { base, normal, orm, glow, color: c.slice(0, 3), alpha: c[3] > 0 }
    })
  }
  convert(fmt, stem, o) {
    const f = enc.encode(fmt), s = enc.encode(stem), only = new Uint8Array(new Uint32Array(o.only || []).buffer)
    const pf = this.put(f), ps = this.put(s), po = this.put(only)
    const n = this.x.ml_export(this.d, pf, f.length, ps, s.length, o.unit, o.up, (o.hidden ? 1 : 0) | (o.textures ? 0 : 2) | (o.zip ? 4 : 0), po, only.length / 4)
    this.free(pf, f.length); this.free(ps, s.length); this.free(po, only.length)
    if (n <= 0) throw n === -1 ? 'nothing' : 'export'
    const out = []
    for (let i = 0; i < n; i++) out.push({ name: dec.decode(this.bytes(this.x.ml_out_name(this.d, i, this.n))), data: this.bytes(this.x.ml_out_data(this.d, i, this.n)) })
    this.x.ml_out_clear(this.d)
    return out
  }
}

const make = async data => { const d = new Doc(await WebAssembly.instantiate(await engine(), {})); d.open(new Uint8Array(data)); return d }
const buffers = (v, set = new Set()) => {
  if (ArrayBuffer.isView(v)) set.add(v.buffer); else if (Array.isArray(v)) v.forEach(x => buffers(x, set)); else if (v && typeof v === 'object') Object.values(v).forEach(x => buffers(x, set))
  return set
}

const jobs = {
  async open({ id, data, textures = [] }) {
    const d = await make(data)
    docs.set(id, d)
    for (const t of textures) d.texture(t.index, new Uint8Array(t.data))
    return { info: d.info, meshes: d.meshes(), looks: d.looks() }
  },
  names: async ({ data }) => (await make(data)).info.textures,
  textures({ id, textures }) { const d = docs.get(id); for (const t of textures) d.texture(t.index, new Uint8Array(t.data)); return d.looks() },
  convert({ id, formats, stem, options }) { const d = docs.get(id); return formats.flatMap(f => d.convert(f, stem, options)) },
  async batch({ data, textures, formats, stem, options }) { const d = await make(data); for (const t of textures) d.texture(t.index, new Uint8Array(t.data)); return formats.flatMap(f => d.convert(f, stem, options)) },
  close({ id }) { docs.delete(id) },
}
let line = Promise.resolve()
onmessage = ({ data: m }) => {
  line = line.then(async () => {
    try { const r = await jobs[m.job](m); postMessage({ seq: m.seq, ok: r }, [...buffers(r)]) }
    catch (e) { if (typeof e !== 'string') docs.delete(m.id); postMessage({ seq: m.seq, error: typeof e === 'string' ? e : 'damaged' }) }
  })
}
