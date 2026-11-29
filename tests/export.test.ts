import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { describe, expect, it } from 'vitest'

interface Summary {
  layer: { index: number; title: string }
  counts: { objects: number; liquid_cells: number; solid_blocks: number }
  render: { has_render: boolean }
}

interface WasmExport {
  summary(): Summary
}

interface WasmModule {
  CuExport: {
    openZip(bytes: Uint8Array): WasmExport
  }
}

// The Node bindings exist only for tests; the browser uses src/wasm.
const require = createRequire(import.meta.url)
const wasm = require('./wasm-node/cu_world_map_web.js') as WasmModule
const fixture = readFileSync(new URL('../fixtures/synthetic.cuwe.zip', import.meta.url))

describe('wasm export reader', () => {
  it('reads the synthetic fixture', () => {
    const exported = wasm.CuExport.openZip(fixture)
    const summary = exported.summary()

    expect(summary.layer.index).toBe(2)
    expect(summary.layer.title).toBe('Hollows')
    expect(summary.counts.objects).toBe(29)
    expect(summary.counts.liquid_cells).toBe(217)
    expect(summary.counts.solid_blocks).toBe(11_265)
    expect(summary.render.has_render).toBe(false)
  })

  it('reports a broken archive', () => {
    expect(() => wasm.CuExport.openZip(new Uint8Array([1, 2, 3]))).toThrow()
  })
})
