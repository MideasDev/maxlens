// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

import { defineConfig } from 'vite'
import { createHash } from 'node:crypto'
import { readdirSync, readFileSync } from 'node:fs'

/** Writes sw.js with the exact list of files of this build, versioned by their contents. */
const offline = () => ({
  name: 'maxlens-offline',
  apply: 'build',
  enforce: 'post',
  // The development server needs a web socket; the published page must not be able to open any.
  transformIndexHtml: html => html.replace(' ws:', ''),
  generateBundle(_, bundle) {
    const hash = createHash('sha256'), files = ['./']
    for (const [name, f] of Object.entries(bundle).sort()) { hash.update(name).update(f.type === 'chunk' ? f.code : f.source); if (name !== 'index.html') files.push(`./${name}`) }
    for (const name of readdirSync('public').filter(n => !n.startsWith('.')).sort()) { hash.update(name).update(readFileSync(`public/${name}`)); files.push(`./${name}`) }
    const template = readFileSync('sw.template.js', 'utf8')
    hash.update(template)
    this.emitFile({ type: 'asset', fileName: 'sw.js', source: template.replace('__FILES__', JSON.stringify(files, null, 2)).replace('__VERSION__', hash.digest('hex').slice(0, 12)) })
  },
})

// Relative paths, so the result works from any folder of any static host.
export default defineConfig({ base: './', plugins: [offline()], build: { target: 'es2022', assetsInlineLimit: 0, chunkSizeWarningLimit: 900 }, worker: { format: 'es' }, server: { port: 5197, strictPort: true } })
