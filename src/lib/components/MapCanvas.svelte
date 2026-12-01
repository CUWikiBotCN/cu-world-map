<script lang="ts">
import { onDestroy, tick, untrack } from 'svelte'
import type { ExportSummary, PickResult, ViewerStats } from '../../types'
import { createViewer, type MapViewer } from '../export'
import { formatBytes, formatCount } from '../format'
import type { ViewSettings } from '../generated/ViewSettings'
import { objectGroupLabel, objectTypeLabel } from '../object-labels'
import type { SceneParts } from '../scene-wire'
import {
  bindViewSettingsApplier,
  FULLBRIGHT_AMBIENT_BOOST,
  updateViewSettings,
  viewSettings,
} from '../stores/view-settings.svelte'
import { zh } from '../strings/zh'
import DisplayPanel from './DisplayPanel.svelte'
import Inspector from './Inspector.svelte'
import SaveImageDialog from './SaveImageDialog.svelte'
import SyncCellDetails from './SyncCellDetails.svelte'
import ZoomControls from './ZoomControls.svelte'

let {
  scene,
  sceneVersion,
  summary,
  startedAt,
  onPick,
  onStarted,
  error = '',
  rebuilding,
  rebuildError,
  onCancelRebuild,
}: {
  scene: SceneParts | null
  sceneVersion: number
  summary: ExportSummary
  startedAt: number
  onPick: () => void
  onStarted: () => void
  error?: string
  rebuilding: boolean
  rebuildError: string
  onCancelRebuild: () => void
} = $props()

let canvas = $state<HTMLCanvasElement | null>(null)
let viewer = $state.raw<MapViewer | null>(null)
let ready = $state(false)
let running = false
let frame = 0
let dirty = true
let stats = $state<ViewerStats | null>(null)
let viewerError = $state('')
let imageDialog = $state.raw<AbortController | null>(null)
let dialogRevision = 0
let saveButton: HTMLButtonElement
let objectQuery = $state('')

function showSearchMatches(keys: string[]) {
  if (viewer?.setSearchTypes(keys)) dirty = true
}
let panel = $state<'display' | 'inspector' | null>(null)
let selection = $state<PickResult | null>(null)
let dragging = $state(false)
let resizeObserver: ResizeObserver | null = null
let pointerId: number | null = null
let lastPointer: [number, number] = [0, 0]
let pointerStart: [number, number] = [0, 0]
let pointerMoved = false
let pendingHover: { x: number; y: number; due: number } | null = null
let hover = $state<{
  x: number
  y: number
  leftward: boolean
  upward: boolean
  object?: PickResult['objects'][number]
  sync?: PickResult['sync']
} | null>(null)
let lastStatsAt = 0
let firstFrameStart: number | null = null
let startedVersion = -1

let displayError = $derived(error || viewerError)

$effect(() => {
  bindViewSettingsApplier(applyViewSettings)
  return () => bindViewSettingsApplier(null)
})

$effect(() => {
  const version = sceneVersion
  if (version === startedVersion) return
  const parts = untrack(() => scene)
  if (!parts) return
  startedVersion = version
  let cancelled = false
  void start(parts, () => cancelled)
  return () => {
    cancelled = true
    stopViewer()
  }
})

onDestroy(stopViewer)

export function replaceScene(parts: SceneParts) {
  if (!viewer) throw new Error(zh.errors.canvasNotMounted)
  closeSaveDialog()
  clearHover()
  viewer.replaceSceneFromParts(parts.header, parts.buffers)
  objectQuery = ''
  selection = null
  viewerError = ''
  lastStatsAt = Number.NEGATIVE_INFINITY
  dirty = true
}

async function start(parts: SceneParts, isCancelled: () => boolean) {
  const element = canvas
  const host = element?.parentElement
  if (!element || !host) {
    viewerError = zh.errors.canvasNotMounted
    onStarted()
    return
  }

  const dpr = Math.min(window.devicePixelRatio || 1, 2)
  const rect = host.getBoundingClientRect()
  const width = Math.max(1, Math.round(rect.width * dpr))
  const height = Math.max(1, Math.round(rect.height * dpr))
  element.width = width
  element.height = height

  try {
    const created = await createViewer(parts, element, width, height)
    if (isCancelled()) {
      created.free()
      return
    }
    viewer = created
    ready = true
    resizeObserver = new ResizeObserver(onResize)
    resizeObserver.observe(host)
    onResize()
    applyViewSettings()
    viewer.focusCamera()
    running = true
    dirty = true
    lastStatsAt = 0
    stats = viewer.stats() as ViewerStats
    firstFrameStart = startedAt || null
    frame = requestAnimationFrame(loop)
    onStarted()
  } catch (cause) {
    if (!isCancelled()) {
      viewerError = errorText(cause)
      onStarted()
    }
  }
}

function stopViewer() {
  closeSaveDialog()
  clearHover()
  running = false
  if (frame) cancelAnimationFrame(frame)
  frame = 0
  firstFrameStart = null
  resizeObserver?.disconnect()
  resizeObserver = null
  if (viewer) {
    try {
      viewer.free()
    } catch {
      // Already freed by a reload.
    }
    viewer = null
  }
  ready = false
  objectQuery = ''
  stats = null
  selection = null
  pointerId = null
  dragging = false
}

function onResize() {
  if (imageDialog) return
  const host = canvas?.parentElement
  if (!viewer || !canvas || !host) return
  const dpr = Math.min(window.devicePixelRatio || 1, 2)
  const rect = host.getBoundingClientRect()
  const width = Math.max(1, Math.round(rect.width * dpr))
  const height = Math.max(1, Math.round(rect.height * dpr))
  if (width === canvas.width && height === canvas.height) return
  clearHover()
  canvas.width = width
  canvas.height = height
  viewer.resize(width, height)
  dirty = true
}

function loop(time: number) {
  if (!running) return
  if (pendingHover && time >= pendingHover.due) {
    showHover(pendingHover.x, pendingHover.y)
  }
  if (dirty && viewer) {
    dirty = false
    try {
      const drawStart = firstFrameStart === null ? 0 : performance.now()
      viewer.draw()
      if (firstFrameStart !== null) {
        const end = performance.now()
        performance.measure('cu.viewer.firstDraw', { start: drawStart, end })
        performance.measure('cu.export.firstFrame', { start: firstFrameStart, end })
        firstFrameStart = null
      }
      if (time - lastStatsAt > 500) {
        stats = viewer.stats() as ViewerStats
        lastStatsAt = time
      }
    } catch (cause) {
      viewerError = errorText(cause)
    }
  }
  frame = requestAnimationFrame(loop)
}

function mapInput(node: HTMLCanvasElement) {
  const wheel = (event: WheelEvent) => {
    if (!viewer) return
    clearHover()
    event.preventDefault()
    const rect = node.getBoundingClientRect()
    const scale = node.width / Math.max(rect.width, 1)
    const factor = Math.exp(-event.deltaY * 0.0015)
    viewer.zoomAt(factor, (event.clientX - rect.left) * scale, (event.clientY - rect.top) * scale)
    dirty = true
  }
  node.addEventListener('wheel', wheel, { passive: false })
  return {
    destroy() {
      node.removeEventListener('wheel', wheel)
    },
  }
}

function onPointerDown(event: PointerEvent) {
  clearHover()
  if (!viewer || !canvas || event.button !== 0 || pointerId !== null) return
  event.preventDefault()
  pointerId = event.pointerId
  lastPointer = [event.clientX, event.clientY]
  pointerStart = [event.clientX, event.clientY]
  pointerMoved = false
  dragging = true
  canvas.setPointerCapture(event.pointerId)
}

function beyondTapThreshold(event: PointerEvent) {
  return (
    Math.abs(event.clientX - pointerStart[0]) > 4 || Math.abs(event.clientY - pointerStart[1]) > 4
  )
}

function onPointerMove(event: PointerEvent) {
  if (!viewer || !canvas) return
  if (pointerId === null) {
    clearHover()
    if (
      event.pointerType !== 'touch' &&
      event.buttons === 0 &&
      (viewSettings.objectHover ||
        (viewSettings.syncOverlay && summary.multiplayer?.role === 'client'))
    ) {
      pendingHover = { x: event.clientX, y: event.clientY, due: performance.now() + 120 }
    }
    return
  }
  if (pointerId !== event.pointerId) return
  if (beyondTapThreshold(event)) pointerMoved = true
  const rect = canvas.getBoundingClientRect()
  const scale = canvas.width / Math.max(rect.width, 1)
  const dx = (event.clientX - lastPointer[0]) * scale
  const dy = (event.clientY - lastPointer[1]) * scale
  lastPointer = [event.clientX, event.clientY]
  viewer.pan(dx, dy)
  dirty = true
}

function onPointerUp(event: PointerEvent) {
  if (pointerId !== event.pointerId) return
  const clicked = !pointerMoved && !beyondTapThreshold(event)
  pointerId = null
  dragging = false
  if (canvas?.hasPointerCapture(event.pointerId)) {
    canvas.releasePointerCapture(event.pointerId)
  }
  if (clicked && event.type === 'pointerup') pickAt(event)
}

function clearHover() {
  pendingHover = null
  hover = null
}

function showHover(clientX: number, clientY: number) {
  pendingHover = null
  if (!canvas || !viewer) return
  const rect = canvas.getBoundingClientRect()
  const x = clientX - rect.left
  const y = clientY - rect.top
  if (x < 0 || y < 0 || x >= rect.width || y >= rect.height) return
  try {
    const picked = pickCanvasPoint(x, y, rect, 'hover')
    const object = viewSettings.objectHover ? picked.objects[0] : undefined
    const sync = viewSettings.syncOverlay ? picked.sync : undefined
    if (object || sync) {
      hover = { x, y, leftward: x > rect.width / 2, upward: y > rect.height / 2, object, sync }
    }
  } catch (cause) {
    viewerError = errorText(cause)
  }
}

function pickCanvasPoint(
  x: number,
  y: number,
  rect: DOMRect,
  mode: 'pick' | 'hover' = 'pick',
): PickResult {
  if (!viewer || !canvas) throw new Error(zh.errors.canvasNotMounted)
  return viewer[mode](
    (x * canvas.width) / rect.width,
    (y * canvas.height) / rect.height,
  ) as PickResult
}

function pickAt(event: PointerEvent) {
  if (!viewer || !canvas) return
  const rect = canvas.getBoundingClientRect()
  try {
    selection = pickCanvasPoint(event.clientX - rect.left, event.clientY - rect.top, rect)
    panel = 'inspector'
  } catch (cause) {
    viewerError = errorText(cause)
  }
}

function onDoubleClick(event: MouseEvent) {
  clearHover()
  if (!viewer || !canvas) return
  const rect = canvas.getBoundingClientRect()
  const scale = canvas.width / Math.max(rect.width, 1)
  viewer.zoomAt(2, (event.clientX - rect.left) * scale, (event.clientY - rect.top) * scale)
  dirty = true
}

function fit() {
  clearHover()
  viewer?.fit()
  dirty = true
}

function focusCamera() {
  clearHover()
  viewer?.focusCamera()
  dirty = true
}

// wasm-bindgen cannot read Svelte 5 $state proxies (Reflect/serde drop fields);
// always pass a plain snapshot across the boundary.
function applyViewSettings(settings: ViewSettings = $state.snapshot(viewSettings) as ViewSettings) {
  closeSaveDialog()
  clearHover()
  if (!viewer) return
  viewer.apply(settings)
  dirty = true
}

function toggleLighting() {
  if (!viewer) return
  updateViewSettings((settings) => {
    settings.lighting = settings.lighting === 'game' ? 'unlit' : 'game'
  })
}

function toggleBackgrounds() {
  updateViewSettings((settings) => {
    settings.backgroundWalls = !settings.backgroundWalls
  })
}

function toggleLiquids() {
  updateViewSettings((settings) => {
    settings.liquids.enabled = !settings.liquids.enabled
  })
}

function toggleFullbright() {
  updateViewSettings((settings) => {
    settings.ambientBoost =
      settings.ambientBoost >= FULLBRIGHT_AMBIENT_BOOST ? 0 : FULLBRIGHT_AMBIENT_BOOST
  })
}

function openSaveDialog() {
  if (!viewer || !ready || rebuilding || imageDialog) return
  clearHover()
  saveButton.focus()
  imageDialog = new AbortController()
}

function closeSaveDialog(restoreFocus = false) {
  const revision = ++dialogRevision
  if (!imageDialog) return
  imageDialog.abort()
  imageDialog = null
  // A viewport resize may have arrived while the export camera was frozen.
  onResize()
  if (restoreFocus) {
    void tick().then(() => {
      if (revision === dialogRevision && !imageDialog && saveButton?.isConnected) {
        saveButton.focus({ preventScroll: true })
      }
    })
  }
}

function errorText(cause: unknown): string {
  if (typeof cause === 'string') return cause
  if (cause instanceof Error) return cause.message
  return String(cause)
}

function layerKind(s: ExportSummary): string {
  return s.layer.override && s.layer.override !== 'None' ? s.layer.override : zh.map.standardLayer
}
</script>

<section class="map-shell">
  <div class="map-frame">
    <canvas
      bind:this={canvas}
      use:mapInput
      class:dragging
      aria-label={zh.map.canvasLabel}
      onpointerdown={onPointerDown}
      onpointermove={onPointerMove}
      onpointerup={onPointerUp}
      onpointerleave={clearHover}
      onlostpointercapture={onPointerUp}
      onpointercancel={onPointerUp}
      ondblclick={onDoubleClick}
    ></canvas>
    {#if hover}
      <div
        class="map-tooltip"
        role="tooltip"
        class:leftward={hover.leftward}
        class:upward={hover.upward}
        style:left={`${hover.x}px`}
        style:top={`${hover.y}px`}
      >
        {#if hover.object}
          <strong>{objectTypeLabel(hover.object.type_key.slice(hover.object.group.length + 1))}</strong>
          <span>{objectGroupLabel(hover.object.group)} · {zh.map.hover.rawName} {hover.object.base_name}</span>
        {/if}
        {#if hover.sync}
          <SyncCellDetails cell={hover.sync} />
        {/if}
      </div>
    {/if}
    <div class="map-topbar">
      <div class="map-heading">
        <span class="eyebrow">{zh.map.layerPrefix} {summary.layer.index} {zh.map.layerSuffix} · {layerKind(summary)}</span>
        <strong>{summary.layer.title}</strong>
      </div>
      <ZoomControls
        lightingAvailable={stats?.lighting_available ?? false}
        lighting={viewSettings.lighting}
        onFocus={focusCamera}
        onFit={fit}
        onToggleLighting={toggleLighting}
        onPick={onPick}
      />
    </div>
    <div class="map-tools" aria-label={zh.map.toolsLabel}>
      <span>{zh.map.layers}</span>
      <button
        type="button"
        class:off={!viewSettings.backgroundWalls}
        aria-pressed={viewSettings.backgroundWalls}
        onclick={toggleBackgrounds}>{zh.map.background}</button
      >
      <button
        type="button"
        class:off={!viewSettings.liquids.enabled}
        aria-pressed={viewSettings.liquids.enabled}
        onclick={toggleLiquids}>{zh.map.liquids}</button
      >
      <span class="divider"></span>
      <button
        type="button"
        class:on={panel === 'display'}
        aria-pressed={panel === 'display'}
        onclick={() => (panel = panel === 'display' ? null : 'display')}>{zh.display.title}</button
      >
      <button
        type="button"
        class:on={panel === 'inspector'}
        aria-pressed={panel === 'inspector'}
        onclick={() => (panel = panel === 'inspector' ? null : 'inspector')}>{zh.inspector.title}</button
      >
      <span class="divider"></span>
      {#if stats?.lighting_available}
        <button
          type="button"
          class:on={viewSettings.ambientBoost >= FULLBRIGHT_AMBIENT_BOOST}
          aria-pressed={viewSettings.ambientBoost >= FULLBRIGHT_AMBIENT_BOOST}
          title={`${zh.map.fullbright.beforeBoost}${FULLBRIGHT_AMBIENT_BOOST}${zh.map.fullbright.afterBoost}`}
          onclick={toggleFullbright}>{zh.map.fullbright.label}</button
        >
      {/if}
      <button bind:this={saveButton} type="button" disabled={!ready || rebuilding} onclick={openSaveDialog}>{zh.map.savePng}</button>
    </div>
    {#if imageDialog && viewer}
      <SaveImageDialog
        {viewer}
        layer={summary.layer.index}
        bloom={viewSettings.post.enabled && viewSettings.post.bloom}
        signal={imageDialog.signal}
        onClose={() => closeSaveDialog(true)}
      />
    {/if}
    <div class="map-hud">
      {#if stats}
        <span>{stats.visible_chunks}/{stats.chunk_total} {zh.summary.fields.chunks}</span>
        <span>{stats.pixels_per_unit.toFixed(2)} px/{zh.map.tileUnit}</span>
        <span>{formatCount(stats.scene.block_instances)} {zh.map.blockUnit}</span>
        <span>wasm {formatBytes(stats.wasm_memory_bytes)}</span>
        {#if stats.lighting_available}
          <span>{viewSettings.lighting === 'game' ? zh.map.lighting : zh.map.unlit}</span>
        {/if}
      {:else}
        <span>{zh.map.preparing}</span>
      {/if}
    </div>
    {#if !ready && !displayError}
      <div class="map-overlay">{zh.map.preparingOverlay}</div>
    {/if}
    {#if displayError}
      <div class="map-overlay error">{displayError}</div>
    {/if}
    {#if panel === 'display' && stats}
      <DisplayPanel
        {stats}
        bind:query={objectQuery}
        onSearch={showSearchMatches}
        client={summary.multiplayer?.role === 'client'}
        onClose={() => (panel = null)}
      />
    {:else if panel === 'inspector'}
      <Inspector {summary} {stats} {selection} onClose={() => (panel = null)} />
    {/if}
    {#if rebuilding}
      <div class="map-overlay rebuild">
        <span role="status">{zh.map.rebuilding}</span>
        <button type="button" onclick={onCancelRebuild}>{zh.map.cancelRebuild}</button>
      </div>
    {:else if rebuildError}
      <div class="map-overlay rebuild error" role="alert">{rebuildError}</div>
    {/if}
  </div>
  <p class="map-hint">{zh.map.hint}</p>
</section>

<style>
  .map-shell {
    margin-top: 0.2rem;
  }

  .map-frame {
    position: relative;
    height: clamp(420px, 68vh, 900px);
    overflow: hidden;
    border: 1px solid var(--border);
    border-radius: 18px;
    background: #070b0e;
  }

  .map-frame :global(canvas) {
    display: block;
    width: 100%;
    height: 100%;
    cursor: grab;
    touch-action: none;
  }

  .map-frame :global(canvas.dragging) {
    cursor: grabbing;
  }

  .map-tooltip {
    --tooltip-x: 12px;
    --tooltip-y: 12px;
    position: absolute;
    z-index: 2;
    display: grid;
    gap: 0.2rem;
    width: max-content;
    max-width: min(44%, 22rem);
    padding: 0.45rem 0.65rem;
    transform: translate(var(--tooltip-x), var(--tooltip-y));
    border: 1px solid var(--border);
    border-radius: 8px;
    background: rgb(7 11 14 / 94%);
    color: var(--text);
    font-size: 0.8rem;
    overflow-wrap: anywhere;
    pointer-events: none;
  }

  .map-tooltip.leftward { --tooltip-x: calc(-100% - 12px); }
  .map-tooltip.upward { --tooltip-y: calc(-100% - 12px); }

  .map-topbar {
    position: absolute;
    top: 0.8rem;
    right: 0.8rem;
    left: 0.8rem;
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 0.8rem;
    pointer-events: none;
  }

  .map-heading {
    display: grid;
    gap: 0.1rem;
    padding: 0.5rem 0.7rem;
    border: 1px solid color-mix(in srgb, var(--border) 80%, transparent);
    border-radius: 12px;
    background: rgb(7 11 14 / 76%);
    backdrop-filter: blur(6px);
  }

  .map-heading strong {
    font-size: 1.05rem;
  }

  .eyebrow {
    margin: 0;
    color: var(--muted);
    font-size: 0.78rem;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }

  .map-tools {
    position: absolute;
    right: 0.75rem;
    bottom: 0.75rem;
    display: flex;
    align-items: center;
    gap: 0.3rem;
    padding: 0.32rem 0.42rem;
    border: 1px solid color-mix(in srgb, var(--border) 70%, transparent);
    border-radius: 9px;
    color: var(--muted);
    background: rgb(7 11 14 / 82%);
    font-size: 0.74rem;
    backdrop-filter: blur(6px);
  }

  .map-tools > span:first-child {
    padding: 0 0.2rem;
  }

  .map-tools .divider {
    width: 1px;
    height: 1rem;
    margin: 0 0.15rem;
    background: var(--border);
  }

  .map-tools button {
    padding: 0.22rem 0.45rem;
    border: 1px solid transparent;
    border-radius: 6px;
    color: var(--text);
    background: transparent;
    font: inherit;
    cursor: pointer;
  }

  .map-tools button:hover {
    border-color: var(--border);
    color: var(--accent);
  }

  .map-tools button.off {
    color: var(--muted);
    text-decoration: line-through;
  }

  .map-tools button.on {
    border-color: color-mix(in srgb, var(--accent) 55%, transparent);
    color: var(--accent);
    background: var(--accent-dim);
  }

  .map-hud {
    position: absolute;
    bottom: 0.75rem;
    left: 0.75rem;
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem 0.7rem;
    padding: 0.4rem 0.6rem;
    border: 1px solid color-mix(in srgb, var(--border) 70%, transparent);
    border-radius: 9px;
    color: var(--muted);
    background: rgb(7 11 14 / 72%);
    font-family: ui-monospace, 'Cascadia Code', monospace;
    font-size: 0.74rem;
    pointer-events: none;
  }

  .map-overlay {
    position: absolute;
    inset: 50% auto auto 50%;
    transform: translate(-50%, -50%);
    padding: 0.55rem 0.8rem;
    border: 1px solid var(--border);
    border-radius: 10px;
    color: var(--text);
    background: rgb(7 11 14 / 88%);
    font-size: 0.86rem;
    white-space: nowrap;
  }

  .map-overlay.error {
    max-width: min(80%, 34rem);
    border-color: color-mix(in srgb, var(--error) 45%, transparent);
    color: var(--error);
    white-space: normal;
  }

  .map-overlay.rebuild {
    inset: auto auto 3rem 50%;
    z-index: 6;
    display: flex;
    align-items: center;
    gap: 0.7rem;
    transform: translateX(-50%);
    pointer-events: none;
  }

  .rebuild button {
    padding: 0.18rem 0.45rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    color: var(--text);
    background: var(--surface);
    font: inherit;
    cursor: pointer;
    pointer-events: auto;
  }

  .map-hint {
    margin: 0.6rem 0 0;
    color: var(--muted);
    font-size: 0.8rem;
  }

  @media (max-width: 760px) {
    .map-frame {
      height: clamp(360px, 58vh, 640px);
    }

    .map-topbar {
      top: 0.5rem;
      right: 0.5rem;
      left: 0.5rem;
    }

    .map-heading {
      padding: 0.4rem 0.55rem;
    }

    .map-tools {
      right: 0.5rem;
      bottom: 0.5rem;
    }

    .map-tools > span:first-child {
      display: none;
    }
  }
</style>
