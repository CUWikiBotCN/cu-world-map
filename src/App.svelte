<script lang="ts">
import { onMount, tick } from 'svelte'
import { createViewer, loadExport, type MapViewer } from './lib/export'
import { formatBytes, formatCount, formatTimestamp } from './lib/format'
import type { ViewSettings } from './lib/generated/ViewSettings'
import type { SceneParts } from './lib/scene-wire'
import {
  bindViewSettingsApplier,
  FULLBRIGHT_AMBIENT_BOOST,
  updateViewSettings,
  viewSettings,
} from './lib/stores/view-settings.svelte'
import type { ExportSummary, ViewerStats } from './types'

let summary = $state<ExportSummary | null>(null)
let fileName = $state('')
let fileSize = $state(0)
let error = $state('')
let busy = $state(false)
let dropActive = $state(false)
let webgpu = $state<'checking' | 'available' | 'missing'>('checking')
let viewerBusy = $state(false)
let viewerError = $state('')
let worldOn = $state(true)
let playerOn = $state(true)
let sceneOn = $state(true)
let stats = $state<ViewerStats | null>(null)
let dragging = $state(false)
let fileInput: HTMLInputElement
let canvas = $state<HTMLCanvasElement | null>(null)
let viewer: MapViewer | null = null
let running = false
let frame = 0
let dirty = true
let lastStatsAt = 0
let firstFrameStart: number | null = null
let resizeObserver: ResizeObserver | null = null
let pointerId: number | null = null
let lastPointer: [number, number] = [0, 0]

onMount(() => {
  bindViewSettingsApplier(applyViewSettings)
  void detectWebgpu()
  window.addEventListener('dragover', onWindowDragOver)
  window.addEventListener('dragleave', onWindowDragLeave)
  window.addEventListener('drop', onWindowDrop)
  window.addEventListener('dragend', onWindowDragEnd)
  return () => {
    window.removeEventListener('dragover', onWindowDragOver)
    window.removeEventListener('dragleave', onWindowDragLeave)
    window.removeEventListener('drop', onWindowDrop)
    window.removeEventListener('dragend', onWindowDragEnd)
    bindViewSettingsApplier(null)
    stopViewer()
  }
})

async function detectWebgpu() {
  const gpu = (
    navigator as Navigator & {
      gpu?: { requestAdapter(): Promise<unknown | null> }
    }
  ).gpu
  if (!gpu) {
    webgpu = 'missing'
    return
  }
  try {
    webgpu = (await gpu.requestAdapter()) ? 'available' : 'missing'
  } catch {
    webgpu = 'missing'
  }
}

function openPicker() {
  if (busy || !fileInput) return
  fileInput.value = ''
  fileInput.click()
}

function onKeydown(event: KeyboardEvent) {
  if (event.key === 'Enter' || event.key === ' ') {
    event.preventDefault()
    openPicker()
  }
}

function onInput(event: Event) {
  const target = event.currentTarget as HTMLInputElement
  void handleFile(target.files?.[0])
}

function hasFiles(event: DragEvent): boolean {
  return event.dataTransfer?.types.includes('Files') ?? false
}

function onWindowDragOver(event: DragEvent) {
  if (!hasFiles(event)) return
  event.preventDefault()
  dropActive = true
}

function onWindowDragLeave(event: DragEvent) {
  if (!hasFiles(event)) return
  if (event.relatedTarget === null) dropActive = false
}

function onWindowDrop(event: DragEvent) {
  if (!hasFiles(event)) return
  event.preventDefault()
  dropActive = false
  void handleFile(event.dataTransfer?.files?.[0])
}

function onWindowDragEnd() {
  dropActive = false
}

async function handleFile(file: File | undefined) {
  if (!file || busy) return
  if (!file.name.toLowerCase().endsWith('.zip')) {
    error = '请选择 CuWorldExport 导出的 .cuwe.zip 文件'
    return
  }

  stopViewer()
  busy = true
  viewerBusy = true
  error = ''
  viewerError = ''
  summary = null
  fileName = file.name
  fileSize = file.size

  const startedAt = performance.now()
  try {
    const bytes = new Uint8Array(await file.arrayBuffer())
    const { scene } = await loadExport(bytes, {
      buildScene: webgpu !== 'missing',
      onSummary: (value) => {
        summary = value
        viewerBusy = webgpu !== 'missing'
      },
    })
    if (scene === null || webgpu === 'missing') {
      viewerError = '当前浏览器没有可用的 WebGPU'
      return
    }
    await tick()
    await startViewer(scene, startedAt)
  } catch (cause) {
    if (summary) {
      stopViewer()
      viewerError = errorText(cause)
    } else {
      error = errorText(cause)
    }
  } finally {
    busy = false
    viewerBusy = false
  }
}

async function startViewer(scene: SceneParts, startedAt: number) {
  const element = canvas
  if (!element) throw new Error('地图画布没有挂载')
  const host = element.parentElement
  if (!host) throw new Error('地图画布没有挂载')
  const dpr = Math.min(window.devicePixelRatio || 1, 2)
  const rect = host.getBoundingClientRect()
  const width = Math.max(1, Math.round(rect.width * dpr))
  const height = Math.max(1, Math.round(rect.height * dpr))
  element.width = width
  element.height = height
  viewer = await createViewer(scene, element, width, height)
  worldOn = true
  playerOn = true
  sceneOn = true
  applyViewSettings()
  applyCategoryLayers()
  viewer.focusCamera()
  resizeObserver = new ResizeObserver(onResize)
  resizeObserver.observe(host)
  running = true
  dirty = true
  lastStatsAt = 0
  stats = viewer.stats() as ViewerStats
  firstFrameStart = startedAt
  frame = requestAnimationFrame(loop)
}

function onResize() {
  const host = canvas?.parentElement
  if (!viewer || !canvas || !host) return
  const dpr = Math.min(window.devicePixelRatio || 1, 2)
  const rect = host.getBoundingClientRect()
  const width = Math.max(1, Math.round(rect.width * dpr))
  const height = Math.max(1, Math.round(rect.height * dpr))
  if (width === canvas.width && height === canvas.height) return
  canvas.width = width
  canvas.height = height
  viewer.resize(width, height)
  dirty = true
}

function loop(time: number) {
  if (!running) return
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

function stopViewer() {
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
  stats = null
  pointerId = null
  dragging = false
}

function mapInput(node: HTMLCanvasElement) {
  const wheel = (event: WheelEvent) => {
    if (!viewer) return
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
  if (!viewer || !canvas || event.button !== 0) return
  event.preventDefault()
  pointerId = event.pointerId
  lastPointer = [event.clientX, event.clientY]
  dragging = true
  canvas.setPointerCapture(event.pointerId)
}

function onPointerMove(event: PointerEvent) {
  if (!viewer || !canvas || pointerId !== event.pointerId) return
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
  pointerId = null
  dragging = false
  if (canvas?.hasPointerCapture(event.pointerId)) {
    canvas.releasePointerCapture(event.pointerId)
  }
}

function onDoubleClick(event: MouseEvent) {
  if (!viewer || !canvas) return
  const rect = canvas.getBoundingClientRect()
  const scale = canvas.width / Math.max(rect.width, 1)
  viewer.zoomAt(2, (event.clientX - rect.left) * scale, (event.clientY - rect.top) * scale)
  dirty = true
}

function fit() {
  viewer?.fit()
  dirty = true
}

function focusCamera() {
  viewer?.focusCamera()
  dirty = true
}

function applyViewSettings(settings: ViewSettings = $state.snapshot(viewSettings) as ViewSettings) {
  if (!viewer) return
  viewer.apply(settings)
  dirty = true
}

function applyCategoryLayers() {
  viewer?.setLayers(worldOn, playerOn, sceneOn)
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

function toggleWorld() {
  worldOn = !worldOn
  applyCategoryLayers()
}

function togglePlayer() {
  playerOn = !playerOn
  applyCategoryLayers()
}

function toggleScene() {
  sceneOn = !sceneOn
  applyCategoryLayers()
}

function toggleFullbright() {
  updateViewSettings((settings) => {
    settings.ambientBoost =
      settings.ambientBoost >= FULLBRIGHT_AMBIENT_BOOST ? 0 : FULLBRIGHT_AMBIENT_BOOST
  })
}

async function savePng() {
  if (!viewer || !canvas || !summary) return
  try {
    viewer.draw()
    const blob = await new Promise<Blob>((resolve, reject) => {
      canvas?.toBlob((value) => {
        if (value) resolve(value)
        else reject(new Error('浏览器没有返回 PNG'))
      }, 'image/png')
    })
    const url = URL.createObjectURL(blob)
    const link = document.createElement('a')
    link.href = url
    link.download = `cu-layer-${summary.layer.index}.png`
    link.click()
    setTimeout(() => URL.revokeObjectURL(url), 1000)
  } catch (cause) {
    viewerError = errorText(cause)
  }
}

function errorText(cause: unknown): string {
  if (typeof cause === 'string') return cause
  if (cause instanceof Error) return cause.message
  return String(cause)
}

function statsRows(s: ExportSummary) {
  return [
    { label: '非空物块', value: formatCount(s.counts.solid_blocks) },
    { label: '液体格', value: formatCount(s.counts.liquid_cells) },
    { label: '对象', value: formatCount(s.counts.objects) },
    { label: '精灵', value: formatCount(s.counts.sprites) },
    { label: '物块种类', value: formatCount(s.counts.palette_tiles) },
    { label: '材质', value: formatCount(s.counts.materials) },
    { label: '其他 Tilemap', value: formatCount(s.counts.tilemaps) },
    { label: '区块', value: `${s.size.chunk_width} × ${s.size.chunk_height}` },
  ]
}

function renderFlags(s: ExportSummary) {
  return [
    { label: '光照衰减表', on: s.render.falloff_lookup },
    { label: '后处理配置', on: s.render.post_processing },
    { label: '视图设置', on: s.render.view },
    { label: '屏幕滤镜', on: s.render.screen_passes },
    { label: '额外精灵', on: s.render.extra_sprites },
  ]
}

function cameraLabel(s: ExportSummary): string {
  if (!s.camera) return '—'
  const [x, y] = s.camera.position
  return `${x.toFixed(1)}, ${y.toFixed(1)} · ${s.camera.orthographic_size.toFixed(1)}`
}

function layerKind(s: ExportSummary): string {
  return s.layer.override && s.layer.override !== 'None' ? s.layer.override : '标准地层'
}
</script>

<main>
  <header class="top">
    <div class="brand">
      <span class="mark" aria-hidden="true">▦</span>
      <div>
        <h1>CU 地层地图</h1>
        <p>在浏览器里打开 CuWorldExport 导出的地层包</p>
      </div>
    </div>
    <a
      class="source"
      href="https://github.com/Werewolf-Wu/cu-world-map"
      target="_blank"
      rel="noreferrer"
    >
      源码
    </a>
  </header>

  {#if summary}
    <section class="map-shell">
      <div class="map-frame">
        <canvas
          bind:this={canvas}
          use:mapInput
          class:dragging
          aria-label="地层地图，可拖动平移和缩放"
          onpointerdown={onPointerDown}
          onpointermove={onPointerMove}
          onpointerup={onPointerUp}
          onpointercancel={onPointerUp}
          ondblclick={onDoubleClick}
        ></canvas>
        <div class="map-topbar">
          <div class="map-heading">
            <span class="eyebrow">第 {summary.layer.index} 层 · {layerKind(summary)}</span>
            <strong>{summary.layer.title}</strong>
          </div>
          <div class="map-actions">
            <button type="button" onclick={focusCamera}>回到相机</button>
            <button type="button" onclick={fit}>整层</button>
            {#if stats?.lighting_available}
              <button type="button" onclick={toggleLighting}>
                {viewSettings.lighting === 'game' ? '无光照' : '光照'}
              </button>
            {/if}
            <button type="button" onclick={openPicker}>换文件</button>
          </div>
        </div>
        <div class="map-tools" aria-label="地图显示选项">
          <span>图层</span>
          <button
            type="button"
            class:off={!viewSettings.backgroundWalls}
            aria-pressed={viewSettings.backgroundWalls}
            onclick={toggleBackgrounds}>背景</button
          >
          <button
            type="button"
            class:off={!viewSettings.liquids.enabled}
            aria-pressed={viewSettings.liquids.enabled}
            onclick={toggleLiquids}>液体</button
          >
          <button
            type="button"
            class:off={!worldOn}
            aria-pressed={worldOn}
            title="导出里的 Unity world 分类"
            onclick={toggleWorld}>世界</button
          >
          <button
            type="button"
            class:off={!playerOn}
            aria-pressed={playerOn}
            title="导出里的 Unity player 分类"
            onclick={togglePlayer}>玩家</button
          >
          <button
            type="button"
            class:off={!sceneOn}
            aria-pressed={sceneOn}
            title="导出里的 Unity scene 分类"
            onclick={toggleScene}>场景</button
          >
          <span class="divider"></span>
          {#if stats?.lighting_available}
            <button
              type="button"
              class:on={viewSettings.ambientBoost >= FULLBRIGHT_AMBIENT_BOOST}
              aria-pressed={viewSettings.ambientBoost >= FULLBRIGHT_AMBIENT_BOOST}
              title={`游戏 fullbright：环境光 +${FULLBRIGHT_AMBIENT_BOOST}，点光源保留`}
              onclick={toggleFullbright}>提亮</button
            >
          {/if}
          <button type="button" onclick={savePng}>存图</button>
        </div>
        <div class="map-hud">
          {#if stats}
            <span>{stats.visible_chunks}/{stats.chunk_total} 区块</span>
            <span>{stats.pixels_per_unit.toFixed(2)} px/格</span>
            <span>{formatCount(stats.scene.block_instances)} 物块</span>
            <span>wasm {formatBytes(stats.wasm_memory_bytes)}</span>
            {#if stats.lighting_available}
              <span>{viewSettings.lighting === 'game' ? '光照' : '无光照'}</span>
            {/if}
          {:else}
            <span>准备地图…</span>
          {/if}
        </div>
        {#if viewerBusy}
          <div class="map-overlay">正在准备地图…</div>
        {/if}
        {#if viewerError}
          <div class="map-overlay error">{viewerError}</div>
        {/if}
      </div>
      <p class="map-hint">
        拖动平移，滚轮或双击缩放。换文件可直接把 .cuwe.zip 拖进窗口；文件只在本地读取，不会上传。
      </p>
    </section>

    <details class="summary-panel">
      <summary>导出信息与统计</summary>
      <div class="summary-body">
        <div class="result-head">
          <div>
            <p class="eyebrow">第 {summary.layer.index} 层 · {layerKind(summary)}</p>
            <h2>{summary.layer.title}</h2>
          </div>
          <span
            class="badge"
            class:good={summary.render.has_render}
            class:bad={!summary.render.has_render}
          >
            {summary.render.has_render ? '渲染参数已导出' : '缺少渲染参数'}
          </span>
        </div>

        <p class="meta">
          {fileName} · {formatBytes(fileSize)} · 解压后 {formatBytes(summary.files.uncompressed_bytes)}
        </p>

        <div class="stats">
          {#each statsRows(summary) as item (item.label)}
            <div class="stat">
              <span>{item.label}</span>
              <strong>{item.value}</strong>
            </div>
          {/each}
        </div>

        <div class="columns">
          <section class="panel">
            <h3>导出信息</h3>
            <dl>
              <dt>地图</dt>
              <dd>{summary.size.width} × {summary.size.height} 格</dd>
              <dt>区块</dt>
              <dd>
                {summary.size.chunk_width} × {summary.size.chunk_height}，每块 {summary.size.chunk_size} 格
              </dd>
              <dt>导出器</dt>
              <dd>{summary.exporter.name} {summary.exporter.version}</dd>
              <dt>游戏</dt>
              <dd>{summary.game.product} {summary.game.version}</dd>
              <dt>Unity</dt>
              <dd>{summary.game.unity}</dd>
              <dt>导出时间</dt>
              <dd>{formatTimestamp(summary.created_utc)}</dd>
              <dt>相机</dt>
              <dd>{cameraLabel(summary)}</dd>
              <dt>格式</dt>
              <dd>{summary.format} v{summary.schema_version}</dd>
            </dl>
          </section>

          <section class="panel">
            <h3>渲染数据</h3>
            <ul class="flags">
              {#each renderFlags(summary) as flag (flag.label)}
                <li>
                  <span>{flag.label}</span>
                  <span class:yes={flag.on} class:no={!flag.on}>{flag.on ? '有' : '无'}</span>
                </li>
              {/each}
            </ul>
            {#if summary.render.notes.length}
              <ul class="notes">
                {#each summary.render.notes as note}
                  <li>{note}</li>
                {/each}
              </ul>
            {/if}
          </section>
        </div>

        {#if summary.warnings.length}
          <details class="warnings">
            <summary>{summary.warnings.length} 条导出警告</summary>
            <ul>
              {#each summary.warnings as warning}
                <li>{warning}</li>
              {/each}
            </ul>
          </details>
        {/if}
      </div>
    </details>
  {:else}
    <div
      class="dropzone"
      class:dragging={dropActive}
      class:busy
      role="button"
      tabindex="0"
      aria-label="选择 CuWorldExport 导出包"
      onclick={openPicker}
      onkeydown={onKeydown}
    >
      <span class="drop-icon" aria-hidden="true">{busy ? '◌' : '⇩'}</span>
      <strong>{busy ? '正在读取导出包…' : '把 .cuwe.zip 拖到这里'}</strong>
      <span class="drop-hint">或点击选择文件。文件只在浏览器里读取，不会上传。</span>
      {#if fileName}
        <small>{fileName}</small>
      {/if}
    </div>
  {/if}

  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  <input
    class="sr-only"
    bind:this={fileInput}
    type="file"
    accept=".zip,application/zip"
    aria-label="选择导出包"
    onchange={onInput}
  />

  {#if dropActive}
    <div class="drop-overlay" aria-hidden="true">
      <div class="drop-overlay-card">
        <span class="drop-icon">⇩</span>
        <strong>松开以打开压缩包</strong>
        <span>会替换当前地图，文件只在本地读取</span>
      </div>
    </div>
  {/if}

  <footer>
    <span>
      非官方工具 · AGPL-3.0-or-later ·
      <a href="https://github.com/Werewolf-Wu/cu-world-map" target="_blank" rel="noreferrer">
        源码与许可证
      </a>
    </span>
    <span class="gpu" class:on={webgpu === 'available'} class:off={webgpu === 'missing'}>
      {webgpu === 'checking'
        ? '检查 WebGPU…'
        : webgpu === 'available'
          ? 'WebGPU 可用'
          : 'WebGPU 不可用'}
    </span>
  </footer>
</main>

<style>
  main {
    width: min(1080px, calc(100% - 2rem));
    margin: 0 auto;
    padding: 2rem 0 3rem;
  }

  .top {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 1rem;
    padding: 0.25rem 0 1.75rem;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 0.9rem;
  }

  .mark {
    display: grid;
    place-items: center;
    width: 2.7rem;
    height: 2.7rem;
    border: 1px solid var(--border);
    border-radius: 0.8rem;
    color: var(--accent);
    background: var(--surface);
    font-size: 1.35rem;
  }

  h1 {
    margin: 0;
    font-size: clamp(1.55rem, 3vw, 2.2rem);
    letter-spacing: 0.02em;
  }

  .brand p {
    margin: 0.2rem 0 0;
    color: var(--muted);
    font-size: 0.9rem;
  }

  .source {
    flex: none;
    margin-top: 0.35rem;
    padding: 0.35rem 0.7rem;
    border: 1px solid var(--border);
    border-radius: 999px;
    font-size: 0.82rem;
    text-decoration: none;
  }

  .source:hover {
    border-color: var(--accent);
  }

  .dropzone {
    display: grid;
    place-items: center;
    gap: 0.45rem;
    padding: 2.7rem 1.5rem;
    border: 1px dashed var(--border);
    border-radius: 18px;
    background: color-mix(in oklab, var(--surface) 86%, transparent);
    text-align: center;
    cursor: pointer;
    transition:
      border-color 0.15s,
      background 0.15s,
      transform 0.15s;
  }

  .dropzone:hover,
  .dropzone.dragging {
    border-color: var(--accent);
    background: var(--accent-dim);
  }

  .dropzone.dragging {
    transform: translateY(-1px);
  }

  .dropzone.busy {
    cursor: progress;
    opacity: 0.8;
  }

  .drop-icon {
    color: var(--accent);
    font-size: 1.9rem;
    line-height: 1;
  }

  .drop-hint,
  .dropzone small {
    color: var(--muted);
    font-size: 0.86rem;
  }

  .dropzone small {
    margin-top: 0.35rem;
    font-family: ui-monospace, 'Cascadia Code', monospace;
    overflow-wrap: anywhere;
  }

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

  .map-frame canvas {
    display: block;
    width: 100%;
    height: 100%;
    cursor: grab;
    touch-action: none;
  }

  .map-frame canvas.dragging {
    cursor: grabbing;
  }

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

  .map-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
    justify-content: flex-end;
    pointer-events: auto;
  }

  .map-actions button {
    padding: 0.34rem 0.62rem;
    border: 1px solid var(--border);
    border-radius: 9px;
    color: var(--text);
    background: rgb(7 11 14 / 76%);
    font-size: 0.78rem;
    cursor: pointer;
    backdrop-filter: blur(6px);
  }

  .map-actions button:hover {
    border-color: var(--accent);
    color: var(--accent);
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

  .drop-overlay {
    position: fixed;
    inset: 0;
    z-index: 100;
    display: grid;
    place-items: center;
    background: rgb(4 8 12 / 72%);
    backdrop-filter: blur(3px);
    pointer-events: none;
  }

  .drop-overlay-card {
    display: grid;
    justify-items: center;
    gap: 0.35rem;
    padding: 1.4rem 2rem;
    border: 1px dashed var(--accent);
    border-radius: 16px;
    background: rgb(7 11 14 / 92%);
    text-align: center;
  }

  .drop-overlay-card strong {
    font-size: 1.05rem;
  }

  .drop-overlay-card span:last-child {
    color: var(--muted);
    font-size: 0.85rem;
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

  .map-hint {
    margin: 0.6rem 0 0;
    color: var(--muted);
    font-size: 0.8rem;
  }

  .summary-panel {
    margin-top: 1.1rem;
    border: 1px solid var(--border);
    border-radius: 16px;
    background: color-mix(in oklab, var(--surface) 92%, transparent);
  }

  .summary-panel > summary {
    padding: 0.8rem 1rem;
    color: var(--muted);
    font-size: 0.86rem;
    cursor: pointer;
  }

  .summary-body {
    padding: 0 1.2rem 1.2rem;
  }

  .result-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 1rem;
  }

  .eyebrow {
    margin: 0;
    color: var(--muted);
    font-size: 0.78rem;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }

  h2 {
    margin: 0.15rem 0 0;
    font-size: clamp(1.4rem, 2.5vw, 1.9rem);
  }

  .badge {
    flex: none;
    padding: 0.3rem 0.7rem;
    border: 1px solid;
    border-radius: 999px;
    font-size: 0.78rem;
    white-space: nowrap;
  }

  .badge.good {
    border-color: color-mix(in srgb, var(--accent) 45%, transparent);
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 10%, transparent);
  }

  .badge.bad {
    border-color: color-mix(in srgb, var(--warning) 45%, transparent);
    color: var(--warning);
    background: color-mix(in srgb, var(--warning) 10%, transparent);
  }

  .meta {
    margin: 0.55rem 0 0;
    color: var(--muted);
    font-size: 0.84rem;
    overflow-wrap: anywhere;
  }

  .stats {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(118px, 1fr));
    gap: 0.6rem;
    margin: 1.2rem 0;
  }

  .stat {
    padding: 0.7rem 0.8rem;
    border: 1px solid var(--border);
    border-radius: 12px;
    background: var(--surface-2);
  }

  .stat span {
    display: block;
    color: var(--muted);
    font-size: 0.76rem;
  }

  .stat strong {
    display: block;
    margin-top: 0.15rem;
    font-family: ui-monospace, 'Cascadia Code', monospace;
    font-size: 1.04rem;
    font-weight: 600;
  }

  .columns {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.9rem;
  }

  .panel {
    padding: 1rem 1.1rem;
    border: 1px solid var(--border);
    border-radius: 14px;
    background: var(--surface-2);
  }

  .panel h3 {
    margin: 0 0 0.8rem;
    color: var(--muted);
    font-size: 0.8rem;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }

  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 0.42rem 0.9rem;
    margin: 0;
    font-size: 0.87rem;
  }

  dt {
    color: var(--muted);
  }

  dd {
    margin: 0;
    text-align: right;
    font-family: ui-monospace, 'Cascadia Code', monospace;
    overflow-wrap: anywhere;
  }

  .flags {
    display: grid;
    gap: 0.38rem;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 0.87rem;
  }

  .flags li {
    display: flex;
    justify-content: space-between;
    gap: 1rem;
  }

  .flags span:last-child {
    font-family: ui-monospace, 'Cascadia Code', monospace;
  }

  .yes {
    color: var(--accent);
  }

  .no {
    color: var(--warning);
  }

  .notes {
    margin: 0.8rem 0 0;
    padding-left: 1.1rem;
    color: var(--muted);
    font-size: 0.82rem;
  }

  .notes li + li {
    margin-top: 0.3rem;
  }

  .warnings {
    margin-top: 1rem;
    padding: 0.75rem 0.9rem;
    border: 1px solid color-mix(in srgb, var(--warning) 30%, var(--border));
    border-radius: 12px;
    background: color-mix(in srgb, var(--warning) 6%, transparent);
  }

  .warnings summary {
    color: var(--warning);
    cursor: pointer;
    font-size: 0.85rem;
  }

  .warnings ul {
    margin: 0.6rem 0 0;
    padding-left: 1.2rem;
    color: var(--muted);
    font-size: 0.83rem;
  }

  .warnings li + li {
    margin-top: 0.25rem;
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

  footer {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 0.6rem 1rem;
    margin-top: 2.5rem;
    padding-top: 1rem;
    border-top: 1px solid var(--border);
    color: var(--muted);
    font-size: 0.8rem;
  }

  .gpu.on {
    color: var(--accent);
  }

  .gpu.off {
    color: var(--warning);
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
    border: 0;
  }

  @media (max-width: 760px) {
    main {
      width: min(100% - 1.2rem, 1080px);
      padding-top: 1.2rem;
    }

    .top {
      align-items: center;
    }

    .columns {
      grid-template-columns: 1fr;
    }

    .summary-body {
      padding: 0 0.9rem 1rem;
    }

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

    .map-actions button {
      padding: 0.3rem 0.5rem;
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
