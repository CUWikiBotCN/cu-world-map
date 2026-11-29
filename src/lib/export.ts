import type { ExportSummary } from '../types'
import init, { CuExport, type MapViewer } from '../wasm/cu_world_map_web.js'

export type { CuExport, MapViewer } from '../wasm/cu_world_map_web.js'

let initialized: Promise<unknown> | null = null

export interface LoadedExport {
  handle: CuExport
  summary: ExportSummary
}

/** Read the archive in wasm and return the metadata shown by the UI. */
export async function loadExport(bytes: Uint8Array): Promise<LoadedExport> {
  initialized ??= init()
  await initialized
  const handle = CuExport.openZip(bytes)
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
