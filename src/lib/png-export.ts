import { zh } from './strings/zh'

export type ExportScope = 'view' | 'full'
export const exportScales = [1, 2, 4] as const
export type ExportScale = (typeof exportScales)[number]
export interface ImagePlan {
  width: number
  height: number
  rgbaBytes: number
  tiles: number
  reason: string | null
}
interface ImageTile {
  x: number
  y: number
  width: number
  height: number
  rgba: Uint8Array<ArrayBuffer>
}

export interface ImageExporter {
  exportPlan(scope: ExportScope, scale: ExportScale): ImagePlan
  exportTile(scope: ExportScope, scale: ExportScale, index: number): Promise<ImageTile>
}

export function pngFilename(layer: number, scope: ExportScope, scale: ExportScale) {
  return `cu-layer-${layer}-${scope}@${scale}x.png`
}

export function limitMessage(reason: string) {
  const reasons = zh.png.limits
  return Object.hasOwn(reasons, reason) ? reasons[reason as keyof typeof reasons] : reasons.invalid
}

export async function renderPng(
  viewer: ImageExporter,
  scope: ExportScope,
  scale: ExportScale,
  signal: AbortSignal,
  onTile: (completed: number) => void,
): Promise<Blob> {
  signal.throwIfAborted()
  const plan = viewer.exportPlan(scope, scale)
  if (plan.reason) throw new Error(limitMessage(plan.reason))
  const canvas = document.createElement('canvas')
  try {
    canvas.width = plan.width
    canvas.height = plan.height
    const context = canvas.getContext('2d')
    if (!context) throw new Error(zh.png.canvasUnavailable)
    for (let index = 0; index < plan.tiles; index++) {
      signal.throwIfAborted()
      const tile = await viewer.exportTile(scope, scale, index)
      signal.throwIfAborted()
      const pixels = new Uint8ClampedArray(
        tile.rgba.buffer,
        tile.rgba.byteOffset,
        tile.rgba.byteLength,
      )
      context.putImageData(new ImageData(pixels, tile.width, tile.height), tile.x, tile.y)
      onTile(index + 1)
    }
    const png = await new Promise<Blob>((resolve, reject) => {
      canvas.toBlob((blob) => {
        if (blob) resolve(blob)
        else reject(new Error(zh.errors.missingPng))
      }, 'image/png')
    })
    signal.throwIfAborted()
    return png
  } finally {
    canvas.width = canvas.height = 0
  }
}

export async function savePngFile(
  viewer: ImageExporter,
  scope: ExportScope,
  scale: ExportScale,
  filename: string,
  signal: AbortSignal,
  onTile: (completed: number) => void,
): Promise<boolean> {
  try {
    const blob = await renderPng(viewer, scope, scale, signal, onTile)
    signal.throwIfAborted()
    downloadPng(blob, filename)
    return true
  } catch (cause) {
    if (signal.aborted) return false
    throw cause
  }
}

function downloadPng(blob: Blob, filename: string) {
  const url = URL.createObjectURL(blob)
  try {
    const link = document.createElement('a')
    link.href = url
    link.download = filename
    link.click()
  } finally {
    setTimeout(() => URL.revokeObjectURL(url), 1000)
  }
}
