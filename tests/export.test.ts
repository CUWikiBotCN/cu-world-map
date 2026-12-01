import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { describe, expect, it } from 'vitest'

interface Summary {
  layer: { index: number; title: string }
  counts: { objects: number; liquid_cells: number; solid_blocks: number }
  render: { has_render: boolean }
}

interface PackedHeader {
  stats: {
    block_instances: bigint
    liquid_instances: bigint
    object_instances: bigint
  }
  atlas_width: number
  atlas_height: number
  atlas_pixels: number
  pick: { blocks: number; fluid: number }
}

interface WasmExport {
  summary(): Summary
  buildScene(settle: boolean): { pack(): [PackedHeader, Uint8Array<ArrayBuffer>[]] }
  free(): void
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
    exported.free()

    expect(summary.layer.index).toBe(2)
    expect(summary.layer.title).toBe('Hollows')
    expect(summary.counts.objects).toBe(29)
    expect(summary.counts.liquid_cells).toBe(217)
    expect(summary.counts.solid_blocks).toBe(11_265)
    expect(summary.render.has_render).toBe(false)
  })

  it('transfers atlas and picking data from the synthetic scene', () => {
    const exported = wasm.CuExport.openZip(fixture)
    const scene = exported.buildScene(true)
    exported.free()

    const packed = scene.pack()
    const [header, buffers] = structuredClone(packed, {
      transfer: packed[1].map((buffer) => buffer.buffer),
    })

    expect(header.stats).toMatchObject({
      block_instances: 11_265n,
      liquid_instances: 217n,
      object_instances: 4n,
    })
    expect([header.atlas_width, header.atlas_height]).toEqual([512, 512])
    expect(buffers[header.atlas_pixels].byteLength).toBe(512 * 512 * 4)
    expect(buffers[header.pick.blocks].byteLength).toBe(128 * 128 * 2)
    expect(buffers[header.pick.fluid].reduce((count, cell) => count + Number(cell > 0), 0)).toBe(
      217,
    )
  })

  it('reports a broken archive', () => {
    expect(() => wasm.CuExport.openZip(new Uint8Array([1, 2, 3]))).toThrow()
  })
})
