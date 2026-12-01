import type { CuExport } from '../wasm/cu_world_map_web.js'
import { indexObjectNames, type ObjectNameIndex } from './object-labels'

export type Json = null | boolean | number | string | Json[] | { [key: string]: Json }
export interface ComponentRecord {
  type: string
  enabled?: boolean
  sprite?: string
  [key: string]: Json | undefined
}
export interface ObjectRecord {
  name: string
  path?: string
  category?: string
  position?: number[]
  components?: ComponentRecord[]
  [key: string]: Json | ComponentRecord[] | undefined
}
export interface InspectionData {
  objectNames: ObjectNameIndex
  rows: Uint8Array<ArrayBuffer>
  ranges: Map<number, [number, number]>
  palette: { block_info?: Json }[]
  liquids: { fluid_value: number; [key: string]: Json }[]
  fluidNames: Map<number, string>
  xform: Uint8Array<ArrayBuffer>
  matrices: Map<string, Json>
  damage: Map<string, Json>
  runtimeSprites: Set<string>
  regions: Map<string, [number, number, number, number]>
  atlas: Uint8Array<ArrayBuffer>
  atlasWidth: number
}

const decoder = new TextDecoder()

/** The worker adds small lookup tables to the transferred buffers. Atlas pixels are shared with the upload. */
export function inspectionData(
  handle: CuExport,
  warnings: string[],
  atlas: Uint8Array<ArrayBuffer>,
  atlasWidth: number,
  regions: InspectionData['regions'],
): InspectionData {
  const file = (path: string) =>
    (handle.fileBytes(path) as Uint8Array<ArrayBuffer> | undefined) ?? new Uint8Array(0)
  function json<T>(path: string, fallback: T): T {
    try {
      const data = file(path)
      return data.length ? (JSON.parse(decoder.decode(data)) as T) : fallback
    } catch {
      warnings.push(`无法读取检查器数据：${path}`)
      return fallback
    }
  }
  const [rows, ranges, instances] = handle.objectRows() as [
    InspectionData['rows'],
    InspectionData['ranges'],
    ObjectNameIndex['instances'],
  ]
  const matrices = new Map<string, Json>()
  for (const line of decoder.decode(file('tile_xform_extra.jsonl')).split('\n')) {
    if (!line.trim()) continue
    try {
      const { x, y, m } = JSON.parse(line)
      if (Array.isArray(m)) matrices.set(`${x},${y}`, m)
    } catch {
      warnings.push('无法读取检查器数据：tile_xform_extra.jsonl')
      break
    }
  }
  const damage = json<{ pos: number[]; damage: Json }[]>('overlays/block_damage.json', [])
  const sprites = json<Record<string, { texture_runtime?: boolean }>>('sprites.json', {})
  const mods = json<{
    cucorelib?: { liquid_tiles?: { fluid_value: number; display_name?: string }[] }
  }>('mods.json', {})
  const fluidNames = new Map<number, string>()
  const registered = mods?.cucorelib?.liquid_tiles
  if (Array.isArray(registered)) {
    for (const row of registered) {
      if (typeof row?.display_name === 'string' && row.display_name.trim()) {
        fluidNames.set(row.fluid_value, row.display_name.trim())
      }
    }
  }
  const tiles = json<{ tiles: InspectionData['palette'] }>('palette.json', { tiles: [] })?.tiles
  const palette = Array.isArray(tiles) ? tiles : []
  const unnamed = palette.flatMap((tile, index) => {
    const info = tile?.block_info
    return info && typeof info === 'object' && 'name' in info && info.name ? [] : [`#${index}`]
  })
  if (unnamed.length) warnings.push(`方块缺少名称：${unnamed.join('、')}`)
  return {
    objectNames: indexObjectNames(instances),
    rows,
    ranges,
    palette,
    liquids:
      json<{ liquids: InspectionData['liquids'] }>('liquids.json', { liquids: [] })?.liquids ?? [],
    fluidNames,
    xform: file('tile_xform.u8.bin'),
    matrices,
    damage: new Map(
      Array.isArray(damage)
        ? damage
            .filter((row) => Array.isArray(row?.pos))
            .map((row) => [row.pos.join(','), row.damage])
        : [],
    ),
    runtimeSprites: new Set(Object.keys(sprites ?? {}).filter((k) => sprites[k]?.texture_runtime)),
    regions,
    atlas,
    atlasWidth,
  }
}

export function readObject(data: InspectionData, id: number): ObjectRecord | null {
  const range = data.ranges.get(id)
  if (!range) return null
  return JSON.parse(
    decoder.decode(data.rows.subarray(range[0], range[0] + range[1])),
  ) as ObjectRecord
}

export function paintPreview(canvas: HTMLCanvasElement, data: InspectionData, sprite: string) {
  const rect = data.regions.get(sprite)
  if (!rect) return
  const [x, y, width, height] = rect
  canvas.width = width
  canvas.height = height
  const ctx = canvas.getContext('2d')
  if (!ctx) return
  const crop = ctx.createImageData(width, height)
  for (let j = 0; j < height; j++) {
    const start = ((y + j) * data.atlasWidth + x) * 4
    crop.data.set(data.atlas.subarray(start, start + width * 4), j * width * 4)
  }
  ctx.putImageData(crop, 0, 0)
}
