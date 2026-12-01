<script lang="ts">
import type { ExportSummary } from '../../types'
import { formatBytes, formatCount, formatTimestamp } from '../format'
import { zh } from '../strings/zh'

let {
  summary,
  fileName,
  fileSize,
}: {
  summary: ExportSummary
  fileName: string
  fileSize: number
} = $props()

function statsRows(s: ExportSummary) {
  return [
    { label: zh.summary.counts.solidBlocks, value: formatCount(s.counts.solid_blocks) },
    { label: zh.summary.counts.liquidCells, value: formatCount(s.counts.liquid_cells) },
    { label: zh.summary.counts.objects, value: formatCount(s.counts.objects) },
    { label: zh.summary.counts.sprites, value: formatCount(s.counts.sprites) },
    { label: zh.summary.counts.paletteTiles, value: formatCount(s.counts.palette_tiles) },
    { label: zh.summary.counts.materials, value: formatCount(s.counts.materials) },
    { label: zh.summary.counts.otherTilemaps, value: formatCount(s.counts.tilemaps) },
    { label: zh.summary.fields.chunks, value: `${s.size.chunk_width} × ${s.size.chunk_height}` },
  ]
}

function renderFlags(s: ExportSummary) {
  return [
    { label: zh.summary.flags.falloffLookup, on: s.render.falloff_lookup },
    { label: zh.summary.flags.postProcessing, on: s.render.post_processing },
    { label: zh.summary.flags.view, on: s.render.view },
    { label: zh.summary.flags.screenPasses, on: s.render.screen_passes },
    { label: zh.summary.flags.extraSprites, on: s.render.extra_sprites },
  ]
}

function cameraLabel(s: ExportSummary): string {
  if (!s.camera) return '—'
  const [x, y] = s.camera.position
  return `${x.toFixed(1)}, ${y.toFixed(1)} · ${s.camera.orthographic_size.toFixed(1)}`
}

function layerKind(s: ExportSummary): string {
  return s.layer.override && s.layer.override !== 'None' ? s.layer.override : zh.map.standardLayer
}
</script>

<details class="summary-panel">
  <summary>{zh.summary.title}</summary>
  <div class="summary-body">
    <div class="result-head">
      <div>
        <p class="eyebrow">{zh.map.layerPrefix} {summary.layer.index} {zh.map.layerSuffix} · {layerKind(summary)}</p>
        <h2>{summary.layer.title}</h2>
      </div>
      <span class="badge" class:good={summary.render.has_render} class:bad={!summary.render.has_render}>
        {summary.render.has_render ? zh.summary.renderPresent : zh.summary.renderMissing}
      </span>
    </div>

    <p class="meta">
      {fileName} · {formatBytes(fileSize)} · {zh.summary.uncompressed} {formatBytes(summary.files.uncompressed_bytes)}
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
        <h3>{zh.summary.exportInfo}</h3>
        <dl>
          <dt>{zh.summary.fields.map}</dt>
          <dd>{summary.size.width} × {summary.size.height} {zh.map.tileUnit}</dd>
          <dt>{zh.summary.fields.chunks}</dt>
          <dd>
            {summary.size.chunk_width} × {summary.size.chunk_height}{zh.summary.chunkSizePrefix}
            {summary.size.chunk_size} {zh.map.tileUnit}
          </dd>
          <dt>{zh.summary.fields.exporter}</dt>
          <dd>{summary.exporter.name} {summary.exporter.version}</dd>
          <dt>{zh.summary.fields.game}</dt>
          <dd>{summary.game.product} {summary.game.version}</dd>
          <dt>{zh.summary.fields.unity}</dt>
          <dd>{summary.game.unity}</dd>
          <dt>{zh.summary.fields.exportedAt}</dt>
          <dd>{formatTimestamp(summary.created_utc)}</dd>
          <dt>{zh.summary.fields.camera}</dt>
          <dd>{cameraLabel(summary)}</dd>
          <dt>{zh.summary.fields.format}</dt>
          <dd>{summary.format} v{summary.schema_version}</dd>
        </dl>
      </section>

      <section class="panel">
        <h3>{zh.summary.renderData}</h3>
        <ul class="flags">
          {#each renderFlags(summary) as flag (flag.label)}
            <li>
              <span>{flag.label}</span>
              <span class:yes={flag.on} class:no={!flag.on}>
                {flag.on ? zh.summary.present : zh.summary.absent}
              </span>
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
        <summary>{summary.warnings.length} {zh.summary.warningCountSuffix}</summary>
        <ul>
          {#each summary.warnings as warning}
            <li>{warning}</li>
          {/each}
        </ul>
      </details>
    {/if}
  </div>
</details>

<style>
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

  @media (max-width: 760px) {
    .columns {
      grid-template-columns: 1fr;
    }

    .summary-body {
      padding: 0 0.9rem 1rem;
    }
  }
</style>
