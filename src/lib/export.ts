import type { ExportSummary } from '../types'
import init, { CuExport } from '../wasm/cu_world_map_web.js'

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
