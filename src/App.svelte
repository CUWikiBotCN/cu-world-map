<script lang="ts">
import { onMount, untrack } from 'svelte'
import DropOverlay from './lib/components/DropOverlay.svelte'
import MapCanvas from './lib/components/MapCanvas.svelte'
import OpenDialog from './lib/components/OpenDialog.svelte'
import StatusBar from './lib/components/StatusBar.svelte'
import TopBar from './lib/components/TopBar.svelte'
import { dropFiles } from './lib/drop-files'
import { loadExport } from './lib/export'
import type { SceneParts } from './lib/scene-wire'
import { setLiquidSettle, viewSettings } from './lib/stores/view-settings.svelte'
import { zh } from './lib/strings/zh'
import { detectWebgpu, type WebgpuStatus } from './lib/webgpu'
import type { ExportSummary } from './types'

let summary = $state<ExportSummary | null>(null)
let scene = $state<SceneParts | null>(null)
let sceneVersion = $state(0)
let fileName = $state('')
let fileSize = $state(0)
let error = $state('')
let mapError = $state('')
let busy = $state(false)
let dropActive = $state(false)
let webgpu = $state<WebgpuStatus>('checking')
let viewerStartedAt = $state(0)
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
  return abortRebuild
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
    mapCanvas.replaceScene(next.scene)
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

async function handleFile(file: File | undefined) {
  if (!file || busy) return
  if (!file.name.toLowerCase().endsWith('.zip')) {
    error = zh.errors.exportFileRequired
    return
  }

  busy = true
  abortRebuild()
  rebuildError = ''
  sourceBytes = null
  error = ''
  mapError = ''
  summary = null
  scene = null
  fileName = file.name
  fileSize = file.size

  const startedAt = performance.now()
  let handedOff = false
  try {
    const bytes = new Uint8Array(await file.arrayBuffer())
    const settle = viewSettings.liquids.settle
    const { scene: next } = await loadExport(bytes, {
      buildScene: webgpu !== 'missing',
      settle,
      onSummary: (value) => {
        summary = value
      },
    })
    if (next === null || webgpu === 'missing') {
      mapError = zh.errors.webgpuUnavailable
      return
    }
    sourceBytes = bytes
    appliedSettle = settle
    requestedSettle = settle
    viewerStartedAt = startedAt
    scene = next
    sceneVersion += 1
    handedOff = true
  } catch (cause) {
    if (summary) {
      mapError = errorText(cause)
    } else {
      error = errorText(cause)
    }
  } finally {
    if (!handedOff) busy = false
  }
}

function handleStarted() {
  busy = false
  scene = null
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
  {#if summary}
    <MapCanvas
      bind:this={mapCanvas}
      {scene}
      {sceneVersion}
      {summary}
      {fileName}
      {fileSize}
      startedAt={viewerStartedAt}
      onPick={openPicker}
      onStarted={handleStarted}
      error={mapError}
      rebuilding={rebuild !== null}
      {rebuildError}
      onCancelRebuild={cancelRebuild}
    />
  {:else}
    <TopBar {busy} onPick={openPicker} />
    <OpenDialog {busy} {fileName} {error} {webgpu} />
  {/if}

  {#if error && summary}
    <p class="error floating" role="alert">{error}</p>
  {/if}

  <input
    hidden
    bind:this={fileInput}
    type="file"
    accept=".zip,application/zip"
    aria-label={zh.open.inputLabel}
    onchange={onInput}
  />

  {#if !summary}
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

  .error {
    margin: 1rem 0 0;
    padding: 0.7rem 0.9rem;
    border: 1px solid color-mix(in srgb, var(--error) 45%, transparent);
    border-radius: 10px;
    color: var(--error);
    background: color-mix(in srgb, var(--error) 10%, transparent);
    font-size: 0.9rem;
  }

  .error.floating {
    position: fixed;
    bottom: calc(32px + 12px);
    left: 50%;
    z-index: 20;
    width: max-content;
    max-width: min(90vw, 34rem);
    margin: 0;
    transform: translateX(-50%);
    background: rgb(20 10 12 / 94%);
  }

</style>
