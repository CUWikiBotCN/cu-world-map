import type { ExportSummary } from '../types'
import init, { createViewerFromSceneParts, type MapViewer } from '../wasm/cu_world_map_web.js'
import { loadObjectLabels } from './object-labels'
import type { SceneParts, SceneRequest, SceneResponse, WorkerPhase } from './scene-wire'

export type { MapViewer } from '../wasm/cu_world_map_web.js'

let initialized: Promise<unknown> | null = null
let groupConfig: Promise<string> | null = null

interface LoadOptions {
  buildScene?: boolean
  settle?: boolean
  signal?: AbortSignal
  onSummary?: (summary: ExportSummary) => void
}

export interface LoadedExport {
  summary: ExportSummary
  scene: SceneParts | null
}

/** The group rules are deployed as data, so editing them needs no wasm rebuild. */
async function loadGroupConfig(): Promise<string> {
  groupConfig ??= fetch(`${import.meta.env.BASE_URL}config/object-groups.json`, {
    cache: 'no-cache',
  })
    .then(async (response) => {
      if (!response.ok) {
        throw new Error(`无法读取分类配置 config/object-groups.json（HTTP ${response.status}）`)
      }
      return response.text()
    })
    .catch((cause) => {
      groupConfig = null
      throw cause
    })
  return groupConfig
}

/** Read the archive in a worker without detaching the caller's bytes. */
export async function loadExport(
  bytes: Uint8Array,
  { buildScene = true, settle = true, signal, onSummary }: LoadOptions = {},
): Promise<LoadedExport> {
  signal?.throwIfAborted()
  const [groups, labels] = await Promise.allSettled([loadGroupConfig(), loadObjectLabels()])
  const warnings: string[] = []
  if (groups.status === 'rejected') {
    warnings.push(`分类配置加载失败，使用内置规则：${String(groups.reason)}`)
  }
  if (labels.status === 'rejected') {
    warnings.push(`类型说明名加载失败，显示原名：${String(labels.reason)}`)
  }
  const configText = groups.status === 'fulfilled' ? groups.value : null
  signal?.throwIfAborted()
  const zip = new Uint8Array(bytes).buffer
  return loadInWorker({ zip, configText, buildScene, settle }, warnings, onSummary, signal)
}

async function loadInWorker(
  request: SceneRequest,
  warnings: string[],
  onSummary: LoadOptions['onSummary'],
  signal: AbortSignal | undefined,
): Promise<LoadedExport> {
  const worker = new Worker(new URL('./scene.worker.ts', import.meta.url), { type: 'module' })
  let onAbort: (() => void) | undefined
  try {
    return await new Promise<LoadedExport>((resolve, reject) => {
      onAbort = () => reject(signal?.reason)
      signal?.addEventListener('abort', onAbort, { once: true })
      let summary: ExportSummary | null = null
      worker.onmessage = ({ data }: MessageEvent<SceneResponse>) => {
        const receivedAt = performance.now()
        try {
          if (data.type === 'error') {
            reject(new Error(data.message))
            return
          }

          const offset = data.timeOrigin - performance.timeOrigin
          if (data.type === 'summary') {
            measureWorker('openZip', data.openZip, offset)
            measureWorker('summary', data.summarize, offset)
            summary = data.summary
            if (warnings.length) summary.warnings = [...(summary.warnings ?? []), ...warnings]
            onSummary?.(summary)
            if (!request.buildScene) resolve({ summary, scene: null })
            return
          }

          measureWorker('buildScene', data.buildScene, offset)
          const detail = { payloadBytes: data.payloadBytes, workerWasmBytes: data.workerWasmBytes }
          measureWorker('pack', data.pack, offset, detail)
          const sentAt = offset + data.sentAt
          performance.measure('cu.export.transfer', {
            start: sentAt,
            end: Math.max(sentAt, receivedAt),
            detail,
          })
          if (!summary) throw new Error('地图处理线程未返回导出信息')
          resolve({ summary, scene: data.parts })
        } catch (cause) {
          reject(cause)
        }
      }
      worker.onerror = (event) => reject(new Error(event.message || '地图处理线程发生错误'))
      worker.onmessageerror = () => reject(new Error('无法读取地图处理线程返回的数据'))
      worker.postMessage(request, [request.zip])
    })
  } finally {
    if (onAbort) signal?.removeEventListener('abort', onAbort)
    worker.terminate()
  }
}

function measureWorker(name: string, phase: WorkerPhase, offset: number, detail?: object) {
  performance.measure(`cu.export.${name}`, {
    start: offset + phase.start,
    end: offset + phase.end,
    detail,
  })
}

/** Reconstruct the worker scene and create the renderer on the canvas's thread. */
export async function createViewer(
  scene: SceneParts,
  canvas: HTMLCanvasElement,
  width: number,
  height: number,
): Promise<MapViewer> {
  initialized ??= init()
  await initialized
  return createViewerFromSceneParts(scene.header, scene.buffers, canvas, width, height)
}
