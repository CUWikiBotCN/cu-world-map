<script lang="ts">
import type { ExportSummary, PickResult, ViewerStats } from '../../types'
import { formatBytes, formatCount, formatTimestamp } from '../format'
import { knownObjectLabel, objectGroupLabel, objectTypeLabel } from '../object-labels'
import { updateViewSettings, viewSettings } from '../stores/view-settings.svelte'
import { zh } from '../strings/zh'
import SyncCellDetails from './SyncCellDetails.svelte'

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

let unnamedTypes = $derived(
  Object.entries(stats?.scene.type_counts ?? {}).filter(
    ([key]) => !knownObjectLabel(key.slice(key.indexOf('/') + 1)),
  ),
)

type Tab = 'layer' | 'selection' | 'data' | 'online'
const TABS: { id: Tab; label: string }[] = [
  { id: 'layer', label: zh.inspector.tabs.layer },
  { id: 'selection', label: zh.inspector.tabs.selection },
  { id: 'data', label: zh.inspector.tabs.data },
  { id: 'online', label: zh.inspector.tabs.online },
]

const { online } = zh.inspector
const syncBands = [
  [online.syncRecent, '#59d787'],
  [online.syncMinute, '#f9d750'],
  [online.syncEarlier, '#81a2bd'],
  [online.syncUnchecked, '#aaa'],
] as const
let selectedTab = $state<Tab>('layer')
const multiplayer = $derived(summary.multiplayer)
const sync = $derived(summary.sync)
const showOnline = $derived(multiplayer != null || sync != null || summary.has_mods)
const tab = $derived(selectedTab === 'online' && !showOnline ? 'layer' : selectedTab)
const inactiveRows = $derived(Array.from(multiplayer?.inactive_by_counts ?? []))
const inactiveTotal = $derived(inactiveRows.reduce((total, [, count]) => total + count, 0))
const unknown = '—'

$effect(() => {
  if (selection) selectedTab = 'selection'
})

function layerKind(s: ExportSummary): string {
  return s.layer.override && s.layer.override !== 'None' ? s.layer.override : zh.map.standardLayer
}

function cameraLabel(s: ExportSummary): string {
  if (!s.camera) return '—'
  const [x, y] = s.camera.position
  return `${x.toFixed(1)}, ${y.toFixed(1)} · ${s.camera.orthographic_size.toFixed(1)}`
}

function roleLabel(role: string | undefined): string {
  switch (role) {
    case 'host':
      return online.host
    case 'client':
      return online.client
    case 'dedicated':
    case 'dedicated_server':
      return online.dedicatedServer
    case 'offline':
      return online.offline
    default:
      return role ?? unknown
  }
}

function inactiveLabel(reason: string): string {
  switch (reason.replace(/^casualties_together:/, '')) {
    case 'chunk_sleep':
      return online.chunkSleep
    case 'cull_world':
      return online.cullWorld
    case 'wallhole_zones':
      return online.wallholeZones
    default:
      return reason
  }
}

function syncStatus(state: string): string {
  const colon = state.indexOf(':')
  const code = colon < 0 ? state : state.slice(0, colon)
  switch (code) {
    case 'off':
      return online.off
    case 'waiting':
      return online.waiting
    case 'running':
      return online.running
    case 'idle':
      return online.idle
    case 'installed':
      return online.installed
    case 'missing':
      return online.missing
    case 'stopped':
    case 'failed': {
      const label = code === 'stopped' ? online.stopped : online.failed
      return colon < 0 ? label : `${label}：${state.slice(colon + 1).trimStart()}`
    }
    default:
      return state
  }
}
</script>

<aside class="inspector" aria-label={zh.inspector.panelLabel}>
  <header>
    <strong>{zh.inspector.title}</strong>
    <button type="button" class="close" aria-label={zh.inspector.closeLabel} onclick={onClose}>×</button>
  </header>

  <nav aria-label={zh.inspector.tabsLabel}>
    {#each TABS.filter((item) => item.id !== 'online' || showOnline) as item (item.id)}
      <button
        type="button"
        class:active={tab === item.id}
        aria-pressed={tab === item.id}
        onclick={() => (selectedTab = item.id)}>{item.label}</button
      >
    {/each}
  </nav>

  <div class="body">
    {#if tab === 'layer'}
      <p class="eyebrow">{zh.map.layerPrefix} {summary.layer.index} {zh.map.layerSuffix} · {layerKind(summary)}</p>
      <h2>{summary.layer.title}</h2>
      <dl>
        <dt>{zh.summary.fields.map}</dt>
        <dd>{summary.size.width} × {summary.size.height} {zh.map.tileUnit}</dd>
        <dt>{zh.summary.fields.chunks}</dt>
        <dd>{summary.size.chunk_width} × {summary.size.chunk_height}</dd>
        <dt>{zh.summary.fields.camera}</dt>
        <dd>{cameraLabel(summary)}</dd>
        {#if stats}
          <dt>{zh.inspector.visibleChunks}</dt>
          <dd>{stats.visible_chunks}/{stats.chunk_total}</dd>
          <dt>{zh.inspector.blockInstances}</dt>
          <dd>{formatCount(stats.scene.block_instances)}</dd>
          <dt>{zh.inspector.liquidInstances}</dt>
          <dd>{formatCount(stats.scene.liquid_instances)}</dd>
          <dt>{zh.inspector.objectInstances}</dt>
          <dd>{formatCount(stats.scene.object_instances)}</dd>
          <dt>{zh.map.lighting}</dt>
          <dd>
            {stats.lighting_available
              ? stats.lighting_enabled ? zh.inspector.gameLighting : zh.inspector.fullbright
              : zh.inspector.lightingUnavailable}
          </dd>
        {/if}
      </dl>
      {#if summary.warnings.length}
        <button type="button" class="warn" onclick={() => (selectedTab = 'data')}>
          {summary.warnings.length} {zh.summary.warningCountSuffix}
        </button>
      {/if}
    {:else if tab === 'selection'}
      {#if !selection}
        <p class="hint">{zh.inspector.selectionHint}</p>
      {:else}
        {#if selection.block}
          <div class="card">
            <span class="eyebrow">{zh.inspector.block} · {selection.block.x}, {selection.block.y}</span>
            <strong>{selection.block.block_name}</strong>
            <span class="mono">id {selection.block.block_id}</span>
            {#if selection.block.liquid}
              <span class="mono">{zh.map.liquids} {selection.block.liquid}</span>
            {/if}
          </div>
        {:else}
          <p class="hint">{zh.inspector.noBlock}</p>
        {/if}
        {#if viewSettings.syncOverlay && selection.sync}
          <div class="card">
            <SyncCellDetails cell={selection.sync} />
          </div>
        {/if}
        {#if selection.objects.length}
          <h3>{zh.inspector.objects} {selection.objects.length}</h3>
          {#each selection.objects as object (object.id)}
            <div class="card">
              <span class="eyebrow">{objectGroupLabel(object.group)} · {object.base_name}</span>
              <strong>{objectTypeLabel(object.type_key.slice(object.group.length + 1))}</strong>
              <span class="mono">{object.name} · id {object.id} · {object.x.toFixed(1)}, {object.y.toFixed(1)}</span>
            </div>
          {/each}
        {/if}
      {/if}
    {:else if tab === 'data'}
      <h3>{zh.inspector.exportTitle}</h3>
      <dl>
        <dt>{zh.summary.fields.exporter}</dt>
        <dd>{summary.exporter.name} {summary.exporter.version}</dd>
        <dt>{zh.summary.fields.game}</dt>
        <dd>{summary.game.product} {summary.game.version}</dd>
        <dt>{zh.summary.fields.unity}</dt>
        <dd>{summary.game.unity}</dd>
        <dt>{zh.summary.fields.format}</dt>
        <dd>{summary.format} v{summary.schema_version}</dd>
        <dt>{zh.summary.fields.exportedAt}</dt>
        <dd>{formatTimestamp(summary.created_utc)}</dd>
        <dt>{zh.inspector.files}</dt>
        <dd>{summary.files.count} · {formatBytes(summary.files.uncompressed_bytes)}</dd>
      </dl>

      <h3>{zh.inspector.statistics}</h3>
      <div class="grid">
        <div><span>{zh.summary.counts.solidBlocks}</span><strong>{formatCount(summary.counts.solid_blocks)}</strong></div>
        <div><span>{zh.summary.counts.liquidCells}</span><strong>{formatCount(summary.counts.liquid_cells)}</strong></div>
        <div><span>{zh.summary.counts.objects}</span><strong>{formatCount(summary.counts.objects)}</strong></div>
        <div><span>{zh.summary.counts.sprites}</span><strong>{formatCount(summary.counts.sprites)}</strong></div>
        <div><span>{zh.summary.counts.paletteTiles}</span><strong>{formatCount(summary.counts.palette_tiles)}</strong></div>
        <div><span>{zh.summary.counts.materials}</span><strong>{formatCount(summary.counts.materials)}</strong></div>
        <div><span>{zh.inspector.tilemap}</span><strong>{formatCount(summary.counts.tilemaps)}</strong></div>
        <div><span>{zh.summary.fields.chunks}</span><strong>{summary.counts.chunks}</strong></div>
      </div>

      {#if unnamedTypes.length}
        <details>
          <summary>{zh.display.unnamedTypes} · {formatCount(unnamedTypes.length)}</summary>
          <ul class="flags">
            {#each unnamedTypes as [key, count] (key)}
              <li><span>{key.slice(key.indexOf('/') + 1)}</span><span>{formatCount(count)}</span></li>
            {/each}
          </ul>
        </details>
      {/if}

      <h3>{zh.summary.renderData}</h3>
      <ul class="flags">
        <li><span>{zh.summary.flags.falloffLookup}</span><span class:yes={summary.render.falloff_lookup}>{summary.render.falloff_lookup ? zh.summary.present : zh.summary.absent}</span></li>
        <li><span>{zh.summary.flags.postProcessing}</span><span class:yes={summary.render.post_processing}>{summary.render.post_processing ? zh.summary.present : zh.summary.absent}</span></li>
        <li><span>{zh.summary.flags.view}</span><span class:yes={summary.render.view}>{summary.render.view ? zh.summary.present : zh.summary.absent}</span></li>
        <li><span>{zh.summary.flags.screenPasses}</span><span class:yes={summary.render.screen_passes}>{summary.render.screen_passes ? zh.summary.present : zh.summary.absent}</span></li>
      </ul>

      {#if summary.warnings.length}
        <h3>{zh.inspector.warnings}</h3>
        <ul class="warnings">
          {#each summary.warnings as warning}
            <li>{warning}</li>
          {/each}
        </ul>
      {/if}
    {:else}
      {#if multiplayer}
        <h3>{online.identity}</h3>
        <dl>
          <dt>{online.role}</dt>
          <dd>{roleLabel(multiplayer.role)}</dd>
          <dt>{online.togetherVersion}</dt>
          <dd>{multiplayer.version ?? unknown}</dd>
          <dt>{online.anonymized}</dt>
          <dd>{multiplayer.anonymized == null ? unknown : multiplayer.anonymized ? online.yes : online.no}</dd>
          <dt>{online.playerCount}</dt>
          <dd>{formatCount(multiplayer.players.length)}</dd>
          <dt>{online.netSyncedObjects}</dt>
          <dd>{multiplayer.net_synced_objects == null ? unknown : formatCount(multiplayer.net_synced_objects)}</dd>
          <dt>{online.lookupsMissing}</dt>
          <dd title={multiplayer.lookups_missing.join(', ')}>{formatCount(multiplayer.lookups_missing.length)}</dd>
          {#each inactiveRows as [reason, count] (reason)}
            <dt>{inactiveLabel(reason)}</dt>
            <dd>{formatCount(count)}</dd>
          {/each}
        </dl>
        {#if multiplayer.inactive_by_counts != null}
          <p class="hint">{online.inactiveHint(formatCount(inactiveTotal))}</p>
        {/if}

        {#if multiplayer.players.length}
          <h3>{online.player}</h3>
          {#if !multiplayer.anonymized}
            <label class="name-setting">
              <input
                type="checkbox"
                checked={viewSettings.showPlayerNames}
                onchange={(event) => updateViewSettings((settings) => {
                  settings.showPlayerNames = event.currentTarget.checked
                })}
              />
              {online.showPlayerNames}
            </label>
            {#if !viewSettings.showPlayerNames}
              <p class="hint">{online.playerNamesHint}</p>
            {/if}
          {/if}
          <table class="players" aria-label={online.player}>
            <thead>
              <tr>
                <th scope="col">#</th>
                <th scope="col">{online.player}</th>
                <th scope="col">{online.charType}</th>
                <th scope="col">{online.position}</th>
                <th scope="col">{online.alive}</th>
              </tr>
            </thead>
            <tbody>
              {#each multiplayer.players as player, i}
                {@const index = player.index ?? i + 1}
                {@const alias = `Player ${index}`}
                <tr>
                  <td>{index}</td>
                  <td class="player-name">
                    {viewSettings.showPlayerNames ? (player.name ?? alias) : alias}
                    {#if player.local}<span class="badge">{online.local}</span>{/if}
                    {#if player.host}<span class="badge">{online.host}</span>{/if}
                    {#if player.body_frozen}
                      <span class="badge" title={online.bodyFrozenHint}>{online.bodyFrozen}</span>
                    {/if}
                  </td>
                  <td>{player.char_type ?? unknown}</td>
                  <td>{player.position ? `${player.position[0].toFixed(1)}, ${player.position[1].toFixed(1)}` : unknown}</td>
                  <td>{player.alive == null ? unknown : player.alive ? online.alive : online.dead}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        {/if}
      {/if}

      {#if summary.has_mods}
        <h3>{online.mods}</h3>
        <p class="hint">{online.modFilePresent}</p>
      {/if}

      {#if sync && multiplayer?.role === 'client'}
        <h3>{online.sync}</h3>
        <dl>
          <dt>{online.role}</dt>
          <dd>{roleLabel(sync.role)}</dd>
          <dt>{online.syncChunkTiles}</dt>
          <dd>{sync.sync_chunk_tiles} {zh.map.tileUnit}</dd>
          <dt>{online.grid}</dt>
          <dd>{sync.grid[0]} × {sync.grid[1]}</dd>
          <dt>{online.log}</dt>
          <dd>{sync.log ? syncStatus(sync.log) : unknown}</dd>
          <dt>{online.regionNow}</dt>
          <dd>({sync.region_now.x}, {sync.region_now.y}) · {sync.region_now.w} × {sync.region_now.h}</dd>
        </dl>
        <label class="sync-toggle">
          <input
            type="checkbox"
            checked={viewSettings.syncOverlay}
            onchange={(event) => updateViewSettings((settings) => {
              settings.syncOverlay = event.currentTarget.checked
            })}
          />
          {online.syncOverlay}
        </label>
        {#if viewSettings.syncOverlay}
          <div class="sync-legend">
            {#if sync.log === 'installed'}
              {#each syncBands as [label, color] (label)}
                <span><i style:--swatch={color}></i>{label}</span>
              {/each}
            {:else}
              <span>{online.syncUnavailable}</span>
            {/if}
            <span><i class="region-swatch"></i>{online.regionNow}</span>
          </div>
        {/if}
        {#if sync.map_sync}
          {@const helper = sync.map_sync}
          <h3>{online.mapSync}</h3>
          <dl>
            <dt>{online.version}</dt>
            <dd>{helper.version}</dd>
            <dt>{online.status}</dt>
            <dd>{syncStatus(helper.state)}</dd>
            <dt>{online.regionsRequested}</dt>
            <dd>{formatCount(helper.regions_requested)}</dd>
            <dt>{online.chunksReceived}</dt>
            <dd>{formatCount(helper.chunks_received)}</dd>
            <dt>{online.confirmedChunks}</dt>
            <dd>{formatCount(helper.confirmed_chunks)}</dd>
          </dl>
        {/if}
      {:else if multiplayer?.role === 'host'}
        <p class="hint">{online.hostSyncHint}</p>
      {/if}
    {/if}
  </div>
</aside>

<style>
  .sync-toggle, .sync-legend, .sync-legend span {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }
  .sync-legend {
    flex-wrap: wrap;
    gap: 0.3rem 0.8rem;
    margin-block: 0.5rem;
    font-size: 0.8rem;
  }
  .sync-legend i {
    width: 1rem;
    height: 0.65rem;
    background: var(--swatch);
  }
  .sync-legend .region-swatch {
    border: 2px dashed #59d7b1;
  }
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

  .name-setting {
    display: flex;
    align-items: center;
    gap: 0.3rem;
    margin-bottom: 0.4rem;
    font-size: 0.8rem;
  }

  .players {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.75rem;
    font-variant-numeric: tabular-nums;
  }

  .players th,
  .players td {
    padding: 0.25rem;
    border-bottom: 1px solid var(--border);
    text-align: left;
    vertical-align: top;
  }

  .players th {
    font-weight: normal;
    color: var(--muted);
  }

  .player-name {
    overflow-wrap: anywhere;
  }

  .badge {
    display: inline-block;
    padding: 0 0.25rem;
    border-radius: 4px;
    color: var(--accent);
    background: var(--accent-dim);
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
      top: auto;
      right: 0.5rem;
      bottom: 3.4rem;
      height: min(48%, 60vh);
      width: calc(100% - 1rem);
    }
  }
</style>
