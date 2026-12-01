<script lang="ts">
import { onDestroy, tick, untrack } from 'svelte'
import type { ExportSummary, PickResult, ViewerStats } from '../../types'
import { createViewer, type MapViewer } from '../export'
import { formatBytes, formatCount } from '../format'
import type { ViewSettings } from '../generated/ViewSettings'
import { MapGesture } from '../map-gesture'
import { objectGroupLabel, objectTypeLabel } from '../object-labels'
import {
  currentLayoutMode,
  type InspectorTab,
  type LayoutMode,
  watchLayoutMode,
} from '../panel-layout'
import type { SceneParts } from '../scene-wire'
import {
  bindViewSettingsApplier,
  updateViewSettings,
  viewSettings,
} from '../stores/view-settings.svelte'
import { zh } from '../strings/zh'
import DisplayPanel from './DisplayPanel.svelte'
import Inspector from './Inspector.svelte'
import MapPanels from './MapPanels.svelte'
import SaveImageDialog from './SaveImageDialog.svelte'
import SyncCellDetails from './SyncCellDetails.svelte'
import ZoomControls from './ZoomControls.svelte'

let {
  scene,
  sceneVersion,
  summary,
  fileName,
  fileSize,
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
  fileName: string
  fileSize: number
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
let chromeHidden = $state(false)
let hintVisible = $state(false)
let hintTimer: ReturnType<typeof setTimeout>
let previousFocus: HTMLElement | null = null
let helpDialog: HTMLDialogElement
let helpButton: HTMLButtonElement
const movement: Record<string, [number, number]> = {
  w: [0, 1],
  arrowup: [0, 1],
  s: [0, -1],
  arrowdown: [0, -1],
  a: [1, 0],
  arrowleft: [1, 0],
  d: [-1, 0],
  arrowright: [-1, 0],
}
const heldKeys = new Set<string>()
let panTime = 0
let saveButton: HTMLButtonElement
let objectQuery = $state('')

function showSearchMatches(keys: string[]) {
  if (viewer?.setSearchTypes(keys)) dirty = true
}
let mode = $state<LayoutMode>(currentLayoutMode())
let panels = $state<ReturnType<typeof MapPanels>>()
let topbarHeight = $state(44)
let statusBar: HTMLElement
let inspectorTab = $state<InspectorTab>('layer')
let selection = $state<PickResult | null>(null)
let dragging = $state(false)
let resizeObserver: ResizeObserver | null = null
let gesture = new MapGesture()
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
let overrideKind = $derived(
  summary.layer.override && summary.layer.override !== 'None' ? summary.layer.override : null,
)

$effect(() => {
  bindViewSettingsApplier(applyViewSettings)
  return () => bindViewSettingsApplier(null)
})

// Panels float over the canvas, so a mode change never resizes it; only the window size does.
$effect(() => {
  return watchLayoutMode((next) => {
    mode = next
  })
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
  resetGesture()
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
  heldKeys.clear()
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
  resetGesture()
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
  if (heldKeys.size && viewer && canvas) {
    let dx = 0,
      dy = 0
    for (const key of heldKeys) {
      dx += movement[key][0]
      dy += movement[key][1]
    }
    const distance = (Math.min(50, Math.max(0, time - panTime)) * 0.48) / (Math.hypot(dx, dy) || 1)
    panTime = time
    if (dx || dy) {
      viewer.pan(
        (dx * distance * canvas.width) / canvas.clientWidth,
        (dy * distance * canvas.height) / canvas.clientHeight,
      )
      dirty = true
    }
  }
  applyGestureMotion()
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

function resetGesture() {
  for (const id of gesture.pointerIds()) {
    if (canvas?.hasPointerCapture(id)) canvas.releasePointerCapture(id)
  }
  gesture = new MapGesture()
  dragging = false
}

function applyGestureMotion() {
  const motion = gesture.takeMotion()
  if (!motion || !viewer || !canvas) return
  const rect = canvas.getBoundingClientRect()
  if (!rect.width || !rect.height) return
  const sx = canvas.width / rect.width
  const sy = canvas.height / rect.height
  const { from, to, factor } = motion
  if (factor === 1) {
    viewer.pan((to.x - from.x) * sx, (to.y - from.y) * sy)
  } else {
    viewer.zoomBetween(
      factor,
      (from.x - rect.left) * sx,
      (from.y - rect.top) * sy,
      (to.x - rect.left) * sx,
      (to.y - rect.top) * sy,
    )
  }
  dirty = true
}

function onPointerDown(event: PointerEvent) {
  clearHover()
  if (!viewer || !canvas || event.button !== 0 || imageDialog) return
  applyGestureMotion()
  if (!gesture.begin(event)) return
  event.preventDefault()
  dragging = true
  canvas.setPointerCapture(event.pointerId)
}

function onPointerMove(event: PointerEvent) {
  if (!viewer || !canvas) return
  if (gesture.active) {
    gesture.move(event)
    return
  }
  clearHover()
  if (
    !chromeHidden &&
    event.pointerType !== 'touch' &&
    event.buttons === 0 &&
    (viewSettings.objectHover ||
      (viewSettings.syncOverlay && summary.multiplayer?.role === 'client'))
  ) {
    pendingHover = { x: event.clientX, y: event.clientY, due: performance.now() + 120 }
  }
}

function onPointerUp(event: PointerEvent) {
  if (!gesture.has(event.pointerId)) return
  const released = event.type === 'pointerup'
  if (released) gesture.move(event)
  applyGestureMotion()
  const tap = gesture.end(event.pointerId, released)
  dragging = gesture.active
  if (canvas?.hasPointerCapture(event.pointerId)) canvas.releasePointerCapture(event.pointerId)
  if (tap) pickAt(event)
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
    if (!chromeHidden) panels?.showSelection()
  } catch (cause) {
    viewerError = errorText(cause)
  }
}

function onDoubleClick(event: MouseEvent) {
  clearHover()
  if (!viewer || !canvas) return
  const rect = canvas.getBoundingClientRect()
  const scale = canvas.width / Math.max(rect.width, 1)
  viewer.zoomAt(
    event.shiftKey ? 0.5 : 2,
    (event.clientX - rect.left) * scale,
    (event.clientY - rect.top) * scale,
  )
  dirty = true
}

function frameMap(wholeLayer: boolean) {
  if (!viewer || !canvas || !panels) return
  const rect = canvas.getBoundingClientRect()
  const area = chromeHidden
    ? rect
    : panels.navigationBounds(
        rect.left,
        rect.top + topbarHeight,
        rect.right,
        statusBar.getBoundingClientRect().top,
      )
  if (area.right <= area.left || area.bottom <= area.top) return
  clearHover()
  viewer.frameMap(
    wholeLayer,
    (area.left - rect.left) / rect.width,
    (area.top - rect.top) / rect.height,
    (area.right - rect.left) / rect.width,
    (area.bottom - rect.top) / rect.height,
  )
  dirty = true
}

/** Rail +/−: zoom about the canvas centre with the same viewer call as the wheel. */
function zoomBy(factor: number) {
  clearHover()
  if (!viewer || !canvas) return
  viewer.zoomAt(factor, canvas.width / 2, canvas.height / 2)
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

function openInspector(tab: InspectorTab) {
  inspectorTab = tab
  panels?.openInspector()
}

function toggleLighting() {
  if (!viewer) return
  updateViewSettings((settings) => {
    settings.lighting = settings.lighting === 'game' ? 'unlit' : 'game'
  })
}

function openSaveDialog() {
  if (!viewer || !ready || rebuilding || imageDialog) return
  heldKeys.clear()
  resetGesture()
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

function toggleChrome() {
  chromeHidden = !chromeHidden
  clearHover()
  clearTimeout(hintTimer)
  hintVisible = chromeHidden
  if (chromeHidden) {
    previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null
    canvas?.focus({ preventScroll: true })
    hintTimer = setTimeout(() => {
      hintVisible = false
    }, 2000)
  } else if (previousFocus?.isConnected && previousFocus !== document.body) {
    const target = previousFocus
    void tick().then(() => target.focus({ preventScroll: true }))
  }
}

function openHelp() {
  heldKeys.clear()
  helpDialog.showModal()
}

function keyboard(event: KeyboardEvent) {
  if (
    event.defaultPrevented ||
    event.isComposing ||
    event.keyCode === 229 ||
    event.altKey ||
    event.ctrlKey ||
    event.metaKey ||
    imageDialog ||
    helpDialog?.open ||
    !ready ||
    rebuilding
  )
    return
  const target = event.target
  if (
    target instanceof HTMLElement &&
    (target.isContentEditable ||
      target.closest('input, textarea, select, [role="textbox"], [role="separator"]'))
  )
    return
  const key = event.key.toLowerCase()
  if (event.shiftKey && !['?', '+'].includes(key)) return
  if (Object.hasOwn(movement, key)) {
    if (!event.repeat && !heldKeys.has(key) && viewer && canvas) {
      const [x, y] = movement[key]
      viewer.pan(
        (8 * x * canvas.width) / canvas.clientWidth,
        (8 * y * canvas.height) / canvas.clientHeight,
      )
      dirty = true
    }
    if (!heldKeys.size) panTime = performance.now()
    heldKeys.add(key)
    clearHover()
  } else {
    if (!['h', 'escape', '0', 'c', '+', '-', 'l', '?'].includes(key)) return
    if (event.repeat && key !== '+' && key !== '-') {
      event.preventDefault()
      return
    }
    switch (key) {
      case 'h':
        toggleChrome()
        break
      case 'escape':
        if (chromeHidden || !panels?.dismissInspector()) selection = null
        break
      case '0':
        frameMap(true)
        break
      case 'c':
        frameMap(false)
        break
      case '+':
        zoomBy(1.5)
        break
      case '-':
        zoomBy(1 / 1.5)
        break
      case 'l':
        if (stats?.lighting_available) toggleLighting()
        break
      case '?':
        openHelp()
        break
    }
  }
  event.preventDefault()
}

onDestroy(() => clearTimeout(hintTimer))

function errorText(cause: unknown): string {
  if (typeof cause === 'string') return cause
  if (cause instanceof Error) return cause.message
  return String(cause)
}

function layerKind(s: ExportSummary): string {
  return s.layer.override && s.layer.override !== 'None' ? s.layer.override : zh.map.standardLayer
}
</script>

<svelte:window onkeydown={keyboard} onkeyup={(event) => heldKeys.delete(event.key.toLowerCase())} onblur={() => heldKeys.clear()} onfocusin={() => heldKeys.clear()} />
<section class="map-frame" style:--topbar-h={`${topbarHeight}px`}>
    <canvas
      tabindex="-1"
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
    <!-- One docked band: layer plate (opens 本层), warnings (opens 数据), lighting, file, export. -->
    <div hidden={chromeHidden}>
    <header class="map-band" data-mode={mode} bind:offsetHeight={topbarHeight}>
      <button
        type="button"
        class="plate"
        aria-controls="map-panel-inspector"
        title={`${zh.map.layerPrefix} ${summary.layer.index} ${zh.map.layerSuffix} · ${layerKind(summary)} · ${summary.layer.title} — ${zh.panels.openLayer}`}
        onclick={() => openInspector('layer')}
      >
        <span class="plate-kicker">
          <span>{zh.map.layerPrefix} {summary.layer.index} {zh.map.layerSuffix}</span>
          {#if overrideKind}
            <span class="kind override">{overrideKind}</span>
          {:else if mode !== 'portrait'}
            <span class="kind">{zh.map.standardLayer}</span>
          {/if}
          <span class="chevron" aria-hidden="true">▾</span>
        </span>
        <span class="plate-name">{summary.layer.title}</span>
      </button>
      {#if summary.warnings.length}
        <button
          type="button"
          class="band-warning"
          aria-controls="map-panel-inspector"
          aria-label={`${summary.warnings.length} ${zh.summary.warningCountSuffix}`}
          title={`${summary.warnings.length} ${zh.summary.warningCountSuffix}`}
          onclick={() => openInspector('data')}
        >
          <span aria-hidden="true">⚠ {summary.warnings.length}</span>
        </button>
      {/if}
      <div class="band-tools">
        <button class="tool help" type="button" bind:this={helpButton} aria-label={zh.map.shortcutHelp} aria-keyshortcuts="?" title={zh.map.shortcutHelp} onclick={openHelp}>?</button>
        {#if stats?.lighting_available}
          <button
            type="button"
            class="tool toggle"
            aria-pressed={viewSettings.lighting === 'game'}
            title={viewSettings.lighting === 'game' ? zh.inspector.gameLighting : zh.inspector.fullbright}
            onclick={toggleLighting}>{zh.map.lighting}</button
          >
          <span class="band-rule" aria-hidden="true"></span>
        {/if}
        <button
          type="button"
          class="tool"
          aria-label={zh.map.openFile}
          title={zh.map.openFile}
          onclick={onPick}>{mode === 'portrait' ? zh.map.openFileShort : zh.map.openFile}</button
        >
        <button
          bind:this={saveButton}
          type="button"
          class="tool save"
          aria-label={zh.map.savePng}
          title={zh.map.savePng}
          disabled={!ready || rebuilding}
          onclick={openSaveDialog}>{mode === 'portrait' ? zh.map.savePngShort : zh.map.savePng}</button
        >
      </div>
    </header>
    {#snippet displayContent()}
      {#if stats}
        <DisplayPanel
          {stats}
          bind:query={objectQuery}
          onSearch={showSearchMatches}
          client={summary.multiplayer?.role === 'client'}
        />
      {:else}
        <p class="panel-placeholder">{displayError || zh.map.preparing}</p>
      {/if}
    {/snippet}
    {#snippet inspectorContent()}
      <Inspector {summary} {stats} {selection} {fileName} {fileSize} bind:selectedTab={inspectorTab} />
    {/snippet}
    {#snippet railContent()}
      <ZoomControls
        orientation={mode === 'portrait' ? 'horizontal' : 'vertical'}
        onZoomIn={() => zoomBy(1.5)}
        onZoomOut={() => zoomBy(1 / 1.5)}
        onFit={() => frameMap(true)}
        onFocus={() => frameMap(false)}
      />
    {/snippet}
    <MapPanels
      bind:this={panels}
      {mode}
      display={displayContent}
      inspector={inspectorContent}
      rail={railContent}
    />
    <footer class="map-status" bind:this={statusBar}>
      <div class="map-hud">
        {#if stats}
          <span>{stats.pixels_per_unit.toFixed(2)} px/{zh.map.tileUnit}</span>
          {#if stats.lighting_available}
            <span>{viewSettings.lighting === 'game' ? zh.map.lighting : zh.map.unlit}</span>
          {/if}
          {#if mode === 'wide'}
            <span>{stats.visible_chunks}/{stats.chunk_total} {zh.summary.fields.chunks}</span>
            <span>{formatCount(stats.scene.block_instances)} {zh.map.blockUnit}</span>
            <span>wasm {formatBytes(stats.wasm_memory_bytes)}</span>
          {/if}
        {:else}
          <span>{zh.map.preparing}</span>
        {/if}
      </div>
      <span class="source">
        {#if mode === 'wide'}{zh.status.notice}{/if}
        <a href="https://github.com/Werewolf-Wu/cu-world-map" target="_blank" rel="noreferrer">
          {zh.status.sourceAndLicense}
        </a>
      </span>
    </footer>
    </div>
    {#if hintVisible}<span class="chrome-hint" role="status">{zh.panels.restoreHint}</span>{/if}
    <dialog class="key-help" bind:this={helpDialog} aria-labelledby="key-title" onclose={() => {
      if (chromeHidden) canvas?.focus()
      else if (document.activeElement === document.body) helpButton?.focus()
    }}>
      <h2 id="key-title">{zh.map.shortcutHelp}</h2>
      <dl>
        {#each zh.shortcuts as [keys, action]}<div><dt>{keys}</dt><dd>{action}</dd></div>{/each}
      </dl>
      <button class="tool" type="button" onclick={() => helpDialog.close()}>{zh.map.closeDialog}</button>
    </dialog>
    {#if imageDialog && viewer}
      <SaveImageDialog
        {viewer}
        layer={summary.layer.index}
        bloom={viewSettings.post.enabled && viewSettings.post.bloom}
        signal={imageDialog.signal}
        onClose={() => closeSaveDialog(true)}
      />
    {/if}

    {#if !ready && !displayError}
      <div class="map-overlay">{zh.map.preparingOverlay}</div>
    {/if}
    {#if displayError}
      <div class="map-overlay error">{displayError}</div>
    {/if}
    {#if rebuilding}
      <div class="map-overlay rebuild">
        <span role="status">{zh.map.rebuilding}</span>
        <button type="button" onclick={onCancelRebuild}>{zh.map.cancelRebuild}</button>
      </div>
    {:else if rebuildError}
      <div class="map-overlay rebuild error" role="alert">{rebuildError}</div>
    {/if}
</section>

<style>
  .chrome-hint {
    position: absolute;
    bottom: 12px;
    right: 12px;
    padding: 6px 12px;
    background: var(--surface);
    color: var(--text);
    pointer-events: none;
  }
  .key-help {
    width: min(25rem, 92vw);
    max-height: 90dvh;
    padding: 1.25rem;
    color: var(--text);
    background: var(--surface);
    border: 1px solid var(--border);
  }
  .key-help::backdrop {
    background: rgb(0 0 0 / 55%);
  }
  .key-help h2 {
    margin: 0;
    font-size: 1.15rem;
  }
  .key-help dl > div {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
    padding: 5px 0;
    border-bottom: 1px solid var(--border);
  }
  .key-help dt {
    font-family: ui-monospace, monospace;
  }
  .key-help dd {
    margin: 0;
    color: var(--muted);
  }
  .help.tool {
    padding: 0 8px;
  }

  .map-frame {
    /* Panels dock flush under the band. */
    --top: var(--topbar-h, 52px);
    position: fixed;
    inset: 0;
    overflow: hidden;
    color: var(--text);
    background: var(--bg);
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
    border-radius: 4px;
    background: var(--surface);
    box-shadow: 0 6px 18px rgb(0 0 0 / 40%);
    color: var(--text);
    font-size: 0.8rem;
    overflow-wrap: anywhere;
    pointer-events: none;
  }

  .map-tooltip.leftward { --tooltip-x: calc(-100% - 12px); }
  .map-tooltip.upward { --tooltip-y: calc(-100% - 12px); }

  /* Top band: one docked strip, hairline-divided, no floating pills. */
  /* Editorial plate: small tracked layer number over the prominent layer name. */
  .plate {
    display: flex;
    flex: 0 1 auto;
    flex-direction: column;
    justify-content: center;
    gap: 1px;
    min-width: 0;
    max-width: 34rem;
    padding: 6px 18px 7px 16px;
    border: 0;
    border-right: 1px solid var(--border);
    color: var(--text);
    background: transparent;
    text-align: left;
    cursor: pointer;
  }

  .plate:hover {
    background: var(--surface);
  }

  .plate-kicker {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    color: var(--muted);
    font-size: 0.7rem;
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.14em;
    white-space: nowrap;
  }

  .kind::before {
    margin-right: 0.45rem;
    content: '·';
  }

  .kind.override {
    color: var(--accent);
  }

  .chevron {
    font-size: 0.6rem;
    letter-spacing: 0;
  }

  .plate:hover .chevron {
    color: var(--accent);
  }

  .plate-name {
    overflow: hidden;
    font-size: 1.12rem;
    font-weight: 600;
    letter-spacing: 0.02em;
    line-height: 1.25;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .band-warning {
    flex: none;
    padding: 0 14px;
    border: 0;
    border-right: 1px solid var(--border);
    color: var(--warning);
    background: transparent;
    font-size: 0.82rem;
    font-variant-numeric: tabular-nums;
    cursor: pointer;
  }

  .band-warning:hover {
    background: var(--surface);
  }

  .band-tools {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    margin-left: auto;
    padding: 0 12px;
  }

  .band-rule {
    align-self: stretch;
    width: 1px;
    margin: 12px 2px;
    background: var(--border);
  }

  .toggle {
    border-color: transparent;
    color: var(--muted);
  }

  .toggle[aria-pressed='true'] {
    border-color: color-mix(in srgb, var(--accent) 40%, transparent);
    color: var(--accent);
    background: var(--accent-dim);
  }

  /* The one solid action in the band. */
  .save {
    border-color: var(--accent);
    color: #1b1407;
    background: var(--accent);
    font-weight: 600;
  }

  .save:hover:not(:disabled) {
    border-color: #ecbd6c;
    background: #ecbd6c;
  }

  .save:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .map-band button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }

  .map-band .save:focus-visible {
    outline-color: var(--text);
    outline-offset: 2px;
  }

  .map-band[data-mode='portrait'] .plate {
    flex: 1 1 auto;
    max-width: none;
    padding: 6px 12px;
  }

  .map-band[data-mode='portrait'] .plate-name {
    font-size: 1rem;
  }

  .map-band[data-mode='portrait'] .band-warning {
    padding: 0 10px;
  }

  .map-band[data-mode='portrait'] .band-tools {
    gap: 6px;
    padding: 0 8px;
  }

  .map-band[data-mode='portrait'] .tool {
    padding: 0 10px;
  }

  .map-hud {
    display: flex;
    gap: 0.7rem;
    min-width: 0;
    overflow: hidden;
    font-family: ui-monospace, 'Cascadia Code', monospace;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .map-hud span + span {
    padding-left: 0.7rem;
    border-left: 1px solid var(--border);
  }

  .source {
    flex: none;
    white-space: nowrap;
  }

  .source a {
    color: var(--text);
    text-decoration-color: var(--border);
  }

  .source a:hover {
    color: var(--accent);
    text-decoration-color: currentColor;
  }

  .panel-placeholder {
    margin: 0;
    padding: 0.8rem;
    color: var(--muted);
    font-size: 0.82rem;
  }

  .map-overlay {
    position: absolute;
    inset: 50% auto auto 50%;
    transform: translate(-50%, -50%);
    padding: 0.55rem 0.8rem;
    border: 1px solid var(--border);
    border-radius: 4px;
    color: var(--text);
    background: var(--surface);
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
    inset: auto auto calc(var(--status-h) + 12px) 50%;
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
    border-radius: 4px;
    color: var(--text);
    background: var(--surface);
    font: inherit;
    cursor: pointer;
    pointer-events: auto;
  }

  @media (pointer: coarse) {
    .map-band {
      min-height: 56px;
    }

    .tool {
      min-width: 44px;
      min-height: 44px;
    }

    .band-warning {
      min-width: 44px;
    }
  }
</style>
