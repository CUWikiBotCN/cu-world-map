import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import {
  type ImageExporter,
  type ImagePlan,
  limitMessage,
  pngFilename,
  renderPng,
  savePngFile,
} from '../src/lib/png-export'

const plan: ImagePlan = { width: 3, height: 1, rgbaBytes: 12, tiles: 2, reason: null }
const png = new Blob(['PNG'], { type: 'image/png' })
const putImageData = vi.fn()
const canvas = {
  width: 0,
  height: 0,
  getContext: () => ({ putImageData }),
  toBlob: vi.fn((callback: (blob: Blob | null) => void) => callback(png)),
}
function viewer(): ImageExporter {
  return {
    exportPlan: () => plan,
    exportTile: vi.fn(async (_scope, _scale, i) => {
      const width = i === 0 ? 2 : 1
      const bytes = new Uint8Array(16)
      bytes.fill(i + 1)
      return { x: i * 2, y: 0, width, height: 1, rgba: bytes.subarray(4, 4 + width * 4) }
    }),
  }
}

beforeEach(() => {
  vi.clearAllMocks()
  vi.stubGlobal('document', { createElement: vi.fn(() => canvas) })
  vi.stubGlobal(
    'ImageData',
    class {
      constructor(
        readonly data: Uint8ClampedArray,
        readonly width: number,
        readonly height: number,
      ) {}
    },
  )
})
afterEach(() => vi.unstubAllGlobals())

it('places each tile at its top-left destination, respecting the returned byte range', async () => {
  const onTile = vi.fn()
  expect(await renderPng(viewer(), 'full', 1, new AbortController().signal, onTile)).toBe(png)
  expect(
    putImageData.mock.calls.map(([image, x, y]) => [image.width, x, y, [...image.data]]),
  ).toEqual([
    [2, 0, 0, Array(8).fill(1)],
    [1, 2, 0, Array(4).fill(2)],
  ])
  expect(onTile.mock.calls).toEqual([[1], [2]])
  expect([canvas.width, canvas.height]).toEqual([0, 0])
  expect(pngFilename(-1, 'full', 4)).toBe('cu-layer--1-full@4x.png')
})

it('rejects unavailable resolutions before allocating a canvas or reading tiles', async () => {
  const source = viewer()
  source.exportPlan = () => ({ ...plan, reason: 'memory' })
  await expect(renderPng(source, 'full', 4, new AbortController().signal, vi.fn())).rejects.toThrow(
    limitMessage('memory'),
  )
  expect(document.createElement).not.toHaveBeenCalled()
  expect(source.exportTile).not.toHaveBeenCalled()
})

it('discards a tile that completes after the scene changed', async () => {
  const controller = new AbortController()
  const source = viewer()
  const tile = source.exportTile
  source.exportTile = async (...args) => {
    controller.abort()
    return tile(...args)
  }
  await expect(renderPng(source, 'view', 1, controller.signal, vi.fn())).rejects.toMatchObject({
    name: 'AbortError',
  })
  expect(putImageData).not.toHaveBeenCalled()
  expect(canvas.toBlob).not.toHaveBeenCalled()
  expect([canvas.width, canvas.height]).toEqual([0, 0])
})

it('reports an unavailable PNG encoder and releases the image backing store', async () => {
  canvas.toBlob.mockImplementationOnce((callback) => callback(null))
  await expect(
    renderPng(viewer(), 'full', 1, new AbortController().signal, vi.fn()),
  ).rejects.toThrow('PNG')
  expect([canvas.width, canvas.height]).toEqual([0, 0])
})

it('cancelling during PNG encoding settles without a late download or error', async () => {
  const controller = new AbortController()
  canvas.toBlob.mockImplementationOnce((finish) => {
    controller.abort()
    finish(png)
  })
  const saved = await savePngFile(viewer(), 'view', 1, 'map.png', controller.signal, vi.fn())
  expect(saved).toBe(false)
  expect(document.createElement).not.toHaveBeenCalledWith('a')
})
