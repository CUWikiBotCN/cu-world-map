import type { ExportSummary } from '../types'

export interface SceneParts {
  header: unknown
  buffers: Uint8Array<ArrayBuffer>[]
}

export interface SceneRequest {
  zip: ArrayBuffer
  configText: string | null
  buildScene: boolean
  settle: boolean
}

export interface WorkerPhase {
  start: number
  end: number
}

export type SceneResponse =
  | {
      type: 'summary'
      summary: ExportSummary
      timeOrigin: number
      openZip: WorkerPhase
      summarize: WorkerPhase
    }
  | {
      type: 'scene'
      parts: SceneParts
      timeOrigin: number
      buildScene: WorkerPhase
      pack: WorkerPhase
      sentAt: number
      payloadBytes: number
      workerWasmBytes: number
    }
  | { type: 'error'; message: string }
