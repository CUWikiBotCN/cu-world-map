import type { ExportSummary } from '../types'
import init, { CuExport, type MapViewer } from '../wasm/cu_world_map_web.js'

export type { CuExport, MapViewer } from '../wasm/cu_world_map_web.js'

let initialized: Promise<unknown> | null = null
let groupConfig: Promise<string> | null = null

export interface LoadedExport {
  handle: CuExport
  summary: ExportSummary
}

/** The group rules are deployed as data, so editing them needs no wasm rebuild. */
async function loadGroupConfig(): Promise<string> {
  groupConfig ??= fetch(`${import.meta.env.BASE_URL}config/object-groups.json`, {
    cache: 'no-cache',
  }).then(async (response) => {
    if (!response.ok) {
      throw new Error(`无法读取分类配置 config/object-groups.json（HTTP ${response.status}）`)
    }
    return response.text()
  })
  return groupConfig
}

/** Read the archive in wasm and return the metadata shown by the UI. */
export async function loadExport(bytes: Uint8Array): Promise<LoadedExport> {
  initialized ??= init()
  await initialized
  const handle = CuExport.openZip(bytes)
  try {
    handle.setGroupConfig(await loadGroupConfig())
  } catch (cause) {
    handle.free()
    throw cause
  }
  return { handle, summary: handle.summary() as ExportSummary }
}

/** Create the WebGPU renderer for an already opened export. */
export async function createViewer(
  handle: CuExport,
  canvas: HTMLCanvasElement,
  width: number,
  height: number,
): Promise<MapViewer> {
  initialized ??= init()
  await initialized
  return handle.createViewer(canvas, width, height)
}
