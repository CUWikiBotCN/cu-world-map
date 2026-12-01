<script lang="ts">
import { onMount, tick, untrack } from 'svelte'
import DropOverlay from './lib/components/DropOverlay.svelte'
import MapCanvas from './lib/components/MapCanvas.svelte'
import OpenDialog from './lib/components/OpenDialog.svelte'
import StatusBar from './lib/components/StatusBar.svelte'
import TopBar from './lib/components/TopBar.svelte'
import { dropFiles } from './lib/drop-files'
import { loadExport, readExportFile } from './lib/export'
import { setLiquidSettle, viewSettings } from './lib/stores/view-settings.svelte'
import { zh } from './lib/strings/zh'
import { detectWebgpu, type WebgpuStatus } from './lib/webgpu'
import type { ExportSummary } from './types'

let summary = $state<ExportSummary | null>(null)
let preview = $state.raw<ExportSummary | null>(null)
const visibleSummary = $derived(summary ?? preview)
let pending = $state.raw<AbortController | null>(null)
let incomingName = $state('')
let phase = $state('')
let retryFile = $state.raw<File | null>(null)
let fileName = $state('')
let fileSize = $state(0)
let error = $state('')
let mapError = $state('')
let lastOpenError = $state('')
const busy = $derived(pending !== null)
let dropActive = $state(false)
let webgpu = $state<WebgpuStatus>('checking')
let fileInput = $state<HTMLInputElement | null>(null)
let mapCanvas = $state<ReturnType<typeof MapCanvas>>()
let sourceBytes: Uint8Array | null = null
let appliedSettle = true
let requestedSettle = true
let rebuild = $state<AbortController | null>(null)
let rebuildError = $state('')

onMount(() => {
  void detectWebgpu().then((status) => {
    webgpu = status
  })
  return () => {
    pending?.abort()
    abortRebuild()
  }
})

$effect(() => {
  const settle = viewSettings.liquids.settle
  if (busy) return
  untrack(() => {
    if (!sourceBytes || settle === requestedSettle) return
    requestedSettle = settle
    abortRebuild()
    rebuildError = ''
    if (settle !== appliedSettle) void rebuildScene(sourceBytes, settle)
  })
})

function abortRebuild() {
  rebuild?.abort()
  rebuild = null
}

function restoreAppliedSettle() {
  requestedSettle = appliedSettle
  setLiquidSettle(appliedSettle)
}

function cancelRebuild() {
  abortRebuild()
  restoreAppliedSettle()
}

async function rebuildScene(bytes: Uint8Array, settle: boolean) {
  const controller = new AbortController()
  rebuild = controller
  try {
    const next = await loadExport(bytes, { settle, signal: controller.signal })
    if (controller.signal.aborted || viewSettings.liquids.settle !== settle) return
    if (!next.scene || !mapCanvas) throw new Error(zh.errors.canvasNotMounted)
    await mapCanvas.loadScene(next.scene, controller.signal)
    controller.signal.throwIfAborted()
    summary = next.summary
    appliedSettle = settle
  } catch (cause) {
    if (!controller.signal.aborted && viewSettings.liquids.settle === settle) {
      restoreAppliedSettle()
      rebuildError = zh.errors.sceneRebuildFailed(errorText(cause))
    }
  } finally {
    if (rebuild === controller) rebuild = null
  }
}

function openPicker() {
  if (busy || !fileInput) return
  fileInput.value = ''
  fileInput.click()
}

function onInput(event: Event) {
  const target = event.currentTarget as HTMLInputElement
  void handleFile(target.files?.[0])
}

function cancelOpen() {
  pending?.abort()
  pending = null
  preview = null
  phase = ''
}

async function handleFile(file: File | undefined) {
  if (!file) return
  cancelOpen()
  retryFile = null
  incomingName = file.name
  error = ''
  if (!file.name.toLowerCase().endsWith('.zip')) {
    error = zh.errors.exportFileRequired
    lastOpenError = `${file.name} · ${error}`
    return
  }

  const startedAt = performance.now()
  const controller = new AbortController()
  const { signal } = controller
  pending = controller
  if (rebuild) {
    abortRebuild()
    requestedSettle = appliedSettle
  }
  phase = zh.open.reading
  try {
    const bytes = await readExportFile(file, signal)
    signal.throwIfAborted()
    const settle = viewSettings.liquids.settle
    phase = zh.open.unpacking
    const next = await loadExport(bytes, {
      buildScene: webgpu !== 'missing',
      settle,
      signal,
      onProgress: (step) => {
        if (!signal.aborted) phase = zh.open[step]
      },
    })
    signal.throwIfAborted()
    if (!next.scene && summary) throw new Error(zh.errors.webgpuUnavailable)
    if (!summary) preview = next.summary
    if (next.scene) {
      phase = zh.open.uploading
      await tick()
      signal.throwIfAborted()
      if (!mapCanvas) throw new Error(zh.errors.canvasNotMounted)
      await mapCanvas.loadScene(next.scene, signal, startedAt)
      signal.throwIfAborted()
    }
    summary = next.summary
    lastOpenError = ''
    fileName = file.name
    fileSize = file.size
    sourceBytes = next.scene ? bytes : null
    requestedSettle = appliedSettle = settle
    mapError = next.scene ? '' : zh.errors.webgpuUnavailable
    rebuildError = ''
  } catch (cause) {
    if (!signal.aborted) {
      error = errorText(cause)
      lastOpenError = `${file.name} · ${error}`
      retryFile = file
    }
  } finally {
    if (pending === controller) {
      pending = null
      preview = null
      phase = ''
    }
  }
}

function errorText(cause: unknown): string {
  if (typeof cause === 'string') return cause
  if (cause instanceof Error) return cause.message
  return String(cause)
}
function onOpenShortcut(event: KeyboardEvent) {
  if (
    event.defaultPrevented ||
    event.isComposing ||
    event.keyCode === 229 ||
    event.altKey ||
    event.shiftKey ||
    !(event.ctrlKey || event.metaKey) ||
    event.key.toLowerCase() !== 'o' ||
    document.querySelector('dialog[open]')
  )
    return
  event.preventDefault()
  if (!event.repeat) openPicker()
}
</script>

<svelte:window onkeydown={onOpenShortcut} />

<main
  use:dropFiles={{
    onFile: handleFile,
    onActive: (active) => {
      dropActive = active
    },
  }}
>
  {#if visibleSummary}
    <MapCanvas
      bind:this={mapCanvas}
      summary={visibleSummary}
      {fileName}
      {fileSize}
      onPick={openPicker}
      error={mapError}
      {lastOpenError}
      rebuilding={rebuild !== null}
      {rebuildError}
      onCancelRebuild={cancelRebuild}
    />
  {:else}
    <TopBar {busy} onPick={openPicker} />
  {/if}

  {#if !visibleSummary || busy || error}
    <OpenDialog floating={!!visibleSummary} {phase} fileName={incomingName} {error} {webgpu}
      onCancel={cancelOpen} onRetry={retryFile ? () => handleFile(retryFile!) : undefined}
      onPick={openPicker} onDismiss={() => { error = ''; retryFile = null }} />
  {/if}

  <input
    hidden
    bind:this={fileInput}
    type="file"
    accept=".zip,application/zip"
    aria-label={zh.open.inputLabel}
    onchange={onInput}
  />

  {#if !visibleSummary}
    <StatusBar {webgpu} />
  {/if}
</main>

{#if dropActive}
  <DropOverlay />
{/if}

<style>
  main {
    position: fixed;
    inset: 0;
    background: var(--bg);
  }

</style>
