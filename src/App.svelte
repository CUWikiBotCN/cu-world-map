<script lang="ts">
import { onMount } from 'svelte'
import { type LoadedExport, loadExport } from './lib/export'
import { formatBytes, formatCount, formatTimestamp } from './lib/format'
import type { ExportSummary } from './types'

let summary = $state<ExportSummary | null>(null)
let fileName = $state('')
let fileSize = $state(0)
let error = $state('')
let busy = $state(false)
let dragging = $state(false)
let webgpu = $state(false)
let fileInput: HTMLInputElement
let loaded: LoadedExport | null = null

onMount(() => {
  webgpu = 'gpu' in navigator
})

function openPicker() {
  if (!busy) fileInput?.click()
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

function onDragOver(event: DragEvent) {
  event.preventDefault()
  dragging = true
}

function onDragLeave() {
  dragging = false
}

function onDrop(event: DragEvent) {
  event.preventDefault()
  dragging = false
  void handleFile(event.dataTransfer?.files?.[0])
}

async function handleFile(file: File | undefined) {
  if (!file || busy) return
  if (!file.name.toLowerCase().endsWith('.zip')) {
    error = '请选择 CuWorldExport 导出的 .cuwe.zip 文件'
    return
  }

  busy = true
  error = ''
  summary = null
  loaded = null
  fileName = file.name
  fileSize = file.size

  try {
    const bytes = new Uint8Array(await file.arrayBuffer())
    loaded = await loadExport(bytes)
    summary = loaded.summary
  } catch (cause) {
    error = errorText(cause)
  } finally {
    busy = false
  }
}

function errorText(cause: unknown): string {
  if (typeof cause === 'string') return cause
  if (cause instanceof Error) return cause.message
  return String(cause)
}

function stats(s: ExportSummary) {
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
    <a class="source" href="https://github.com/Werewolf-Wu/cu-world-map" target="_blank" rel="noreferrer">
      源码
    </a>
  </header>

  <div
    class="dropzone"
    class:dragging
    class:busy
    role="button"
    tabindex="0"
    aria-label="选择 CuWorldExport 导出包"
    onclick={openPicker}
    onkeydown={onKeydown}
    ondragover={onDragOver}
    ondragleave={onDragLeave}
    ondrop={onDrop}
  >
    <span class="drop-icon" aria-hidden="true">{busy ? '◌' : '⇩'}</span>
    <strong>{busy ? '正在读取导出包…' : '把 .cuwe.zip 拖到这里'}</strong>
    <span class="drop-hint">或点击选择文件。文件只在浏览器里读取，不会上传。</span>
    {#if fileName}
      <small>{fileName}</small>
    {/if}
    <input
      class="sr-only"
      bind:this={fileInput}
      type="file"
      accept=".zip,application/zip"
      aria-label="选择导出包"
      onchange={onInput}
    />
  </div>

  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  {#if summary}
    <section class="result" aria-live="polite">
      <div class="result-head">
        <div>
          <p class="eyebrow">第 {summary.layer.index} 层 · {layerKind(summary)}</p>
          <h2>{summary.layer.title}</h2>
        </div>
        <span class="badge" class:good={summary.render.has_render} class:bad={!summary.render.has_render}>
          {summary.render.has_render ? '渲染参数已导出' : '缺少渲染参数'}
        </span>
      </div>

      <p class="meta">
        {fileName} · {formatBytes(fileSize)} · 解压后 {formatBytes(summary.files.uncompressed_bytes)}
      </p>

      <div class="stats">
        {#each stats(summary) as item (item.label)}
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
            <dd>{summary.size.chunk_width} × {summary.size.chunk_height}，每块 {summary.size.chunk_size} 格</dd>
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

      <p class="stage-note">骨架版本：已读取导出元数据，地图绘制将在下一个提交接入。</p>
    </section>
  {/if}

  <footer>
    <span>
      AGPL-3.0-or-later ·
      <a href="https://github.com/Werewolf-Wu/cu-world-map" target="_blank" rel="noreferrer">源码与许可证</a>
    </span>
    <span class="gpu" class:on={webgpu} class:off={!webgpu}>
      {webgpu ? 'WebGPU 可用' : 'WebGPU 不可用'}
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

  .error {
    margin: 1rem 0 0;
    padding: 0.7rem 0.9rem;
    border: 1px solid color-mix(in srgb, var(--error) 45%, transparent);
    border-radius: 10px;
    color: var(--error);
    background: color-mix(in srgb, var(--error) 10%, transparent);
    font-size: 0.9rem;
  }

  .result {
    margin-top: 1.4rem;
    padding: 1.4rem;
    border: 1px solid var(--border);
    border-radius: 18px;
    background: color-mix(in oklab, var(--surface) 92%, transparent);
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

  .stage-note {
    margin: 1rem 0 0;
    color: var(--muted);
    font-size: 0.82rem;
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

    .result {
      padding: 1rem;
    }
  }
</style>
