/// <reference lib="webworker" />

import type { ExportSummary } from '../types'
import init, { CuExport, type WorkerScene, wasmMemoryBytes } from '../wasm/cu_world_map_web.js'
import { inspectionData } from './inspection'
import type { SceneRequest, SceneResponse } from './scene-wire'

const worker = self as unknown as DedicatedWorkerGlobalScope

worker.onmessage = (event: MessageEvent<SceneRequest>) => {
  void loadScene(event.data)
}
worker.onmessageerror = () => {
  worker.postMessage({
    type: 'error',
    message: '地图处理线程无法读取导出包数据',
  } satisfies SceneResponse)
}

async function loadScene({ zip, configText, buildScene, settle }: SceneRequest) {
  try {
    await init()
    const timeOrigin = performance.timeOrigin
    const openStart = performance.now()
    const handle = CuExport.openZip(new Uint8Array(zip))
    const openEnd = performance.now()

    let scene: WorkerScene
    let buildStart: number
    let buildEnd: number
    try {
      if (configText !== null) handle.setGroupConfig(configText)

      const summaryStart = performance.now()
      const summary = handle.summary() as ExportSummary
      worker.postMessage({
        type: 'summary',
        summary,
        timeOrigin,
        openZip: { start: openStart, end: openEnd },
        summarize: { start: summaryStart, end: performance.now() },
      } satisfies SceneResponse)
      if (!buildScene) return

      buildStart = performance.now()
      scene = handle.buildScene(settle)
      buildEnd = performance.now()
      worker.postMessage({ type: 'packing' } satisfies SceneResponse)
      const packStart = performance.now()
      const regions = scene.spriteRegions()
      const [header, buffers] = scene.pack() as [
        { atlas_width: number; atlas_pixels: number; warnings: string[] },
        Uint8Array<ArrayBuffer>[],
      ]
      const inspection = inspectionData(
        handle,
        header.warnings,
        buffers[header.atlas_pixels],
        header.atlas_width,
        regions,
      )
      const packEnd = performance.now()
      const transfer = [...buffers, inspection.rows, inspection.xform].map(
        (buffer) => buffer.buffer,
      )
      const payloadBytes = transfer.reduce((total, buffer) => total + buffer.byteLength, 0)
      const workerWasmBytes = wasmMemoryBytes()
      worker.postMessage(
        {
          type: 'scene',
          parts: { header, buffers, inspection },
          timeOrigin,
          buildScene: { start: buildStart, end: buildEnd },
          pack: { start: packStart, end: packEnd },
          payloadBytes,
          workerWasmBytes,
          sentAt: performance.now(),
        } satisfies SceneResponse,
        transfer,
      )
    } finally {
      handle.free()
    }
  } catch (cause) {
    worker.postMessage({
      type: 'error',
      message: cause instanceof Error ? cause.message : String(cause),
    } satisfies SceneResponse)
  }
}
