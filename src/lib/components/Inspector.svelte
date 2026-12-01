<script lang="ts">
import type { ExportSummary, PickResult, ViewerStats } from '../../types'
import { formatBytes, formatCount, formatTimestamp } from '../format'

let {
  summary,
  stats,
  selection,
  onClose,
}: {
  summary: ExportSummary
  stats: ViewerStats | null
  selection: PickResult | null
  onClose: () => void
} = $props()

type Tab = 'layer' | 'selection' | 'data' | 'online'
const TABS: { id: Tab; label: string }[] = [
  { id: 'layer', label: '本层' },
  { id: 'selection', label: '选中' },
  { id: 'data', label: '数据' },
  { id: 'online', label: '联机与模组' },
]

let tab = $state<Tab>('layer')

$effect(() => {
  if (selection) tab = 'selection'
})

function layerKind(s: ExportSummary): string {
  return s.layer.override && s.layer.override !== 'None' ? s.layer.override : '标准地层'
}

function cameraLabel(s: ExportSummary): string {
  if (!s.camera) return '—'
  const [x, y] = s.camera.position
  return `${x.toFixed(1)}, ${y.toFixed(1)} · ${s.camera.orthographic_size.toFixed(1)}`
}
</script>

<aside class="inspector" aria-label="检查器">
  <header>
    <strong>检查</strong>
    <button type="button" class="close" aria-label="收起检查器" onclick={onClose}>×</button>
  </header>

  <nav aria-label="检查器标签">
    {#each TABS as item (item.id)}
      <button
        type="button"
        class:active={tab === item.id}
        aria-pressed={tab === item.id}
        onclick={() => (tab = item.id)}>{item.label}</button
      >
    {/each}
  </nav>

  <div class="body">
    {#if tab === 'layer'}
      <p class="eyebrow">第 {summary.layer.index} 层 · {layerKind(summary)}</p>
      <h2>{summary.layer.title}</h2>
      <dl>
        <dt>地图</dt>
        <dd>{summary.size.width} × {summary.size.height} 格</dd>
        <dt>区块</dt>
        <dd>{summary.size.chunk_width} × {summary.size.chunk_height}</dd>
        <dt>相机</dt>
        <dd>{cameraLabel(summary)}</dd>
        {#if stats}
          <dt>可见区块</dt>
          <dd>{stats.visible_chunks}/{stats.chunk_total}</dd>
          <dt>物块实例</dt>
          <dd>{formatCount(stats.scene.block_instances)}</dd>
          <dt>液体实例</dt>
          <dd>{formatCount(stats.scene.liquid_instances)}</dd>
          <dt>对象实例</dt>
          <dd>{formatCount(stats.scene.object_instances)}</dd>
          <dt>光照</dt>
          <dd>{stats.lighting_available ? (stats.lighting_enabled ? '游戏光照' : '全亮') : '不可用'}</dd>
        {/if}
      </dl>
      {#if summary.warnings.length}
        <button type="button" class="warn" onclick={() => (tab = 'data')}>
          {summary.warnings.length} 条导出警告
        </button>
      {/if}
    {:else if tab === 'selection'}
      {#if !selection}
        <p class="hint">在地图上单击方块或物体以查看详情。拖动不会触发选择。</p>
      {:else}
        {#if selection.block}
          <div class="card">
            <span class="eyebrow">方块 · {selection.block.x}, {selection.block.y}</span>
            <strong>{selection.block.block_name}</strong>
            <span class="mono">id {selection.block.block_id}</span>
            {#if selection.block.liquid}
              <span class="mono">液体 {selection.block.liquid}</span>
            {/if}
          </div>
        {:else}
          <p class="hint">该位置没有方块。</p>
        {/if}
        {#if selection.objects.length}
          <h3>物体 {selection.objects.length}</h3>
          {#each selection.objects as object (object.id)}
            <div class="card">
              <span class="eyebrow">{object.group} · {object.type_key}</span>
              <strong>{object.name || object.base_name}</strong>
              <span class="mono">id {object.id} · {object.x.toFixed(1)}, {object.y.toFixed(1)}</span>
            </div>
          {/each}
        {/if}
      {/if}
    {:else if tab === 'data'}
      <h3>导出</h3>
      <dl>
        <dt>导出器</dt>
        <dd>{summary.exporter.name} {summary.exporter.version}</dd>
        <dt>游戏</dt>
        <dd>{summary.game.product} {summary.game.version}</dd>
        <dt>Unity</dt>
        <dd>{summary.game.unity}</dd>
        <dt>格式</dt>
        <dd>{summary.format} v{summary.schema_version}</dd>
        <dt>导出时间</dt>
        <dd>{formatTimestamp(summary.created_utc)}</dd>
        <dt>文件</dt>
        <dd>{summary.files.count} · {formatBytes(summary.files.uncompressed_bytes)}</dd>
      </dl>

      <h3>统计</h3>
      <div class="grid">
        <div><span>非空物块</span><strong>{formatCount(summary.counts.solid_blocks)}</strong></div>
        <div><span>液体格</span><strong>{formatCount(summary.counts.liquid_cells)}</strong></div>
        <div><span>对象</span><strong>{formatCount(summary.counts.objects)}</strong></div>
        <div><span>精灵</span><strong>{formatCount(summary.counts.sprites)}</strong></div>
        <div><span>物块种类</span><strong>{formatCount(summary.counts.palette_tiles)}</strong></div>
        <div><span>材质</span><strong>{formatCount(summary.counts.materials)}</strong></div>
        <div><span>Tilemap</span><strong>{formatCount(summary.counts.tilemaps)}</strong></div>
        <div><span>区块</span><strong>{summary.counts.chunks}</strong></div>
      </div>

      <h3>渲染数据</h3>
      <ul class="flags">
        <li><span>光照衰减表</span><span class:yes={summary.render.falloff_lookup}>{summary.render.falloff_lookup ? '有' : '无'}</span></li>
        <li><span>后处理配置</span><span class:yes={summary.render.post_processing}>{summary.render.post_processing ? '有' : '无'}</span></li>
        <li><span>视图设置</span><span class:yes={summary.render.view}>{summary.render.view ? '有' : '无'}</span></li>
        <li><span>屏幕滤镜</span><span class:yes={summary.render.screen_passes}>{summary.render.screen_passes ? '有' : '无'}</span></li>
      </ul>

      {#if summary.warnings.length}
        <h3>警告</h3>
        <ul class="warnings">
          {#each summary.warnings as warning}
            <li>{warning}</li>
          {/each}
        </ul>
      {/if}
    {:else}
      <p class="hint">当前导出摘要还没有联机/模组字段。</p>
      <dl>
        <dt>对象</dt>
        <dd>{formatCount(summary.counts.objects)}</dd>
        <dt>物块种类</dt>
        <dd>{formatCount(summary.counts.palette_tiles)}</dd>
        <dt>材质</dt>
        <dd>{formatCount(summary.counts.materials)}</dd>
      </dl>
      <p class="hint">玩家、net_synced、同步计数和模组表需要导出器 0.3.2 字段，在 S3-1 接入。</p>
    {/if}
  </div>
</aside>

<style>
  .inspector {
    position: absolute;
    top: 4.1rem;
    right: 0.75rem;
    bottom: 4.1rem;
    z-index: 5;
    display: flex;
    flex-direction: column;
    width: min(21rem, calc(100% - 1.5rem));
    border: 1px solid var(--border);
    border-radius: 14px;
    background: rgb(7 11 14 / 94%);
    box-shadow: 0 12px 32px rgb(0 0 0 / 35%);
    backdrop-filter: blur(8px);
    overflow: hidden;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.6rem 0.75rem;
    border-bottom: 1px solid var(--border);
    font-size: 0.9rem;
  }

  .close {
    border: 0;
    color: var(--muted);
    background: transparent;
    font-size: 1.1rem;
    cursor: pointer;
  }

  nav {
    display: flex;
    gap: 0.2rem;
    padding: 0.4rem 0.45rem;
    border-bottom: 1px solid var(--border);
  }

  nav button {
    flex: 1;
    padding: 0.25rem 0.2rem;
    border: 1px solid transparent;
    border-radius: 6px;
    color: var(--muted);
    background: transparent;
    font-size: 0.72rem;
    cursor: pointer;
  }

  nav button.active {
    border-color: var(--accent);
    color: var(--accent);
    background: var(--accent-dim);
  }

  .body {
    flex: 1;
    overflow: auto;
    padding: 0.7rem 0.8rem 0.9rem;
  }

  .eyebrow {
    margin: 0;
    color: var(--muted);
    font-size: 0.72rem;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }

  h2 {
    margin: 0.15rem 0 0.7rem;
    font-size: 1.15rem;
  }

  h3 {
    margin: 1rem 0 0.45rem;
    color: var(--muted);
    font-size: 0.76rem;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }

  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 0.32rem 0.7rem;
    margin: 0;
    font-size: 0.8rem;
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

  .hint {
    color: var(--muted);
    font-size: 0.8rem;
    line-height: 1.45;
  }

  .card {
    display: grid;
    gap: 0.18rem;
    margin: 0.45rem 0;
    padding: 0.55rem 0.6rem;
    border: 1px solid var(--border);
    border-radius: 9px;
    background: var(--surface-2);
  }

  .card strong {
    font-size: 0.88rem;
  }

  .mono {
    color: var(--muted);
    font-family: ui-monospace, 'Cascadia Code', monospace;
    font-size: 0.74rem;
  }

  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.35rem;
  }

  .grid div {
    padding: 0.4rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface-2);
  }

  .grid span {
    display: block;
    color: var(--muted);
    font-size: 0.7rem;
  }

  .grid strong {
    display: block;
    margin-top: 0.1rem;
    font-family: ui-monospace, 'Cascadia Code', monospace;
    font-size: 0.88rem;
  }

  .flags {
    display: grid;
    gap: 0.3rem;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 0.8rem;
  }

  .flags li {
    display: flex;
    justify-content: space-between;
    gap: 0.6rem;
  }

  .yes {
    color: var(--accent);
  }

  .warnings {
    margin: 0;
    padding-left: 1.1rem;
    color: var(--muted);
    font-size: 0.76rem;
    line-height: 1.4;
  }

  .warn {
    margin-top: 0.8rem;
    padding: 0.35rem 0.55rem;
    border: 1px solid color-mix(in srgb, var(--warning) 40%, var(--border));
    border-radius: 7px;
    color: var(--warning);
    background: transparent;
    font-size: 0.78rem;
    cursor: pointer;
  }

  @media (max-width: 760px) {
    .inspector {
      top: 3.4rem;
      right: 0.5rem;
      bottom: 3.4rem;
      width: calc(100% - 1rem);
    }
  }
</style>
