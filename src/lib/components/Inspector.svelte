<script lang="ts">
import { tick } from 'svelte'
import type { ExportSummary, PickResult, ViewerStats } from '../../types'
import { formatBytes, formatCount, formatTimestamp } from '../format'
import type { InspectionData } from '../inspection'
import { knownObjectLabel, nameEntry, nameSource } from '../object-labels'
import type { InspectorTab } from '../panel-layout'
import { updateViewSettings, viewSettings } from '../stores/view-settings.svelte'
import { zh } from '../strings/zh'
import SelectionDetails from './SelectionDetails.svelte'

let {
  inspection,
  lastOpenError,
  solo,
  onSolo,
  onLocate,
  onFocus,
  debug,
  frameMs,
  summary,
  stats,
  selection,
  fileName,
  fileSize,
  selectedTab = $bindable('layer'),
}: {
  inspection?: InspectionData
  lastOpenError: string
  solo: string | null
  onSolo: (key: string) => void
  onLocate: (x: number, y: number) => void
  onFocus: () => void
  debug: boolean
  frameMs: number
  summary: ExportSummary
  stats: ViewerStats | null
  selection: PickResult | null
  fileName: string
  fileSize: number
  /** Bindable so the layer title and warning badge can open a specific tab. */
  selectedTab?: InspectorTab
} = $props()

let warningHeading = $state<HTMLElement>()
let resourceWarning = $state('')
$effect(() => {
  void summary
  resourceWarning = ''
})
export async function showWarnings(message = '') {
  resourceWarning = message
  selectedTab = 'data'
  await tick()
  warningHeading?.focus({ preventScroll: true })
  warningHeading?.scrollIntoView({ block: 'nearest' })
}
let unnamedTypes = $derived(
  Object.entries(stats?.scene.type_counts ?? {}).filter(([key]) => {
    const identity = key.slice(key.indexOf('/') + 1)
    const type = inspection?.objectNames.types.get(identity)
    if (!type || !summary.names) return !knownObjectLabel(identity)
    const entry = nameEntry(summary.names, type.ref)
    return (
      (!entry?.text || entry.missing) &&
      !knownObjectLabel(type.ref.key || '') &&
      !Array.from(type.prefabs).some((name) => knownObjectLabel(name))
    )
  }),
)

type Tab = InspectorTab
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
      {#if summary.names}<p class="meta">导出语言 · {summary.names.language_name} {summary.names.language}
        {#if summary.layer.title_ref} · {nameSource(summary.names, summary.layer.title_ref)}{/if}</p>{/if}
      <dl>
        <dt>{zh.summary.fields.map}</dt>
        <dd>{summary.size.width} × {summary.size.height} {zh.map.tileUnit}</dd>
        <dt>{zh.summary.fields.chunks}</dt>
        <dd>
          {summary.size.chunk_width} × {summary.size.chunk_height}{zh.summary.chunkSizePrefix}
          {summary.size.chunk_size} {zh.map.tileUnit}
        </dd>
        <dt>{zh.summary.fields.camera}</dt>
        <dd>{cameraLabel(summary)} {#if summary.camera}<button onclick={onFocus}>{zh.zoom.focusCamera}</button>{/if}</dd>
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
        <button type="button" class="warn" onclick={() => showWarnings()}>
          {summary.warnings.length} {zh.summary.warningCountSuffix}
        </button>
      {/if}
      <p class="hint">{zh.map.hint}</p>
    {:else if tab === 'selection'}
      {#if !selection}
        <p class="hint">{zh.inspector.selectionHint}</p>
      {:else}
        {#key selection}<SelectionDetails names={summary.names} {selection} data={inspection} size={summary.size} {solo} {onSolo} {onLocate} onWarnings={showWarnings}/>{/key}
      {/if}
    {:else if tab === 'data'}
      {#if lastOpenError}
        <h3>{zh.open.failed}</h3>
        <p>{lastOpenError}</p>
      {/if}
      <h3>{zh.inspector.exportTitle}</h3>
      <p class="meta">
        {fileName} · {formatBytes(fileSize)} · {zh.summary.uncompressed} {formatBytes(summary.files.uncompressed_bytes)}
      </p>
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
      <p class="render-state" class:yes={summary.render.has_render}>
        {summary.render.has_render ? zh.summary.renderPresent : zh.summary.renderMissing}
      </p>
      <ul class="flags">
        <li><span>{zh.summary.flags.falloffLookup}</span><span class:yes={summary.render.falloff_lookup}>{summary.render.falloff_lookup ? zh.summary.present : zh.summary.absent}</span></li>
        <li><span>{zh.summary.flags.postProcessing}</span><span class:yes={summary.render.post_processing}>{summary.render.post_processing ? zh.summary.present : zh.summary.absent}</span></li>
        <li><span>{zh.summary.flags.view}</span><span class:yes={summary.render.view}>{summary.render.view ? zh.summary.present : zh.summary.absent}</span></li>
        <li><span>{zh.summary.flags.screenPasses}</span><span class:yes={summary.render.screen_passes}>{summary.render.screen_passes ? zh.summary.present : zh.summary.absent}</span></li>
        <li><span>{zh.summary.flags.extraSprites}</span><span class:yes={summary.render.extra_sprites}>{summary.render.extra_sprites ? zh.summary.present : zh.summary.absent}</span></li>
      </ul>
      {#if summary.render.notes.length}
        <ul class="warnings">
          {#each summary.render.notes as note}
            <li>{note}</li>
          {/each}
        </ul>
      {/if}

      {#if debug && stats}<h3>{zh.panels.debug}</h3><p>CPU {frameMs.toFixed(1)} ms · wasm {formatBytes(stats.wasm_memory_bytes)} · GPU {formatBytes(stats.gpu_buffer_bytes)} · {stats.visible_chunks}/{stats.chunk_total} {zh.summary.fields.chunks}</p>{/if}
      {#if summary.warnings.length || resourceWarning}
        <h3 bind:this={warningHeading} tabindex="-1">{zh.inspector.warnings}</h3>
        {#if resourceWarning}<p>{resourceWarning}</p>{/if}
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
    gap: 0.5rem;
  }
  .sync-toggle {
    min-height: 30px;
    margin-top: 0.4rem;
    cursor: pointer;
  }
  .sync-legend {
    flex-wrap: wrap;
    gap: 0.3rem 0.9rem;
    margin-block: 0.4rem 0;
    color: var(--muted);
    font-size: 0.8125rem;
  }
  /* Swatches are data colours from the map overlay, not UI accents. */
  .sync-legend i {
    width: 0.9rem;
    height: 0.6rem;
    background: var(--swatch);
  }
  .sync-legend .region-swatch {
    border: 2px dashed #59d7b1;
  }

  /* Fills the panel slot from MapPanels; only the body scrolls. */
  .inspector {
    --pad: 0.75rem;
    --mono: ui-monospace, 'Cascadia Code', monospace;

    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    min-height: 0;
    color: var(--text);
    font-size: 0.8125rem;
    line-height: 1.4;
    color-scheme: dark;
  }

  /* Tabs read as an underlined index, not a row of capsules. */
  nav {
    display: flex;
    padding: 0 calc(var(--pad) - 0.35rem);
    border-bottom: 1px solid var(--border);
  }

  nav button {
    flex: 1;
    min-height: 36px;
    margin-bottom: -1px;
    padding: 0 0.35rem;
    border: 0;
    border-bottom: 2px solid transparent;
    color: var(--muted);
    background: transparent;
    font: inherit;
    font-size: 0.8125rem;
    cursor: pointer;
  }

  nav button:hover {
    color: var(--text);
  }

  nav button.active {
    border-bottom-color: var(--accent);
    color: var(--text);
    font-weight: 600;
  }

  .body {
    flex: 1 1 auto;
    min-height: 0;
    overflow: auto;
    overscroll-behavior: contain;
    padding: 0.75rem var(--pad) 1rem;
  }

  .eyebrow {
    margin: 0;
    color: var(--muted);
    font-size: 0.75rem;
  }

  h2 {
    margin: 0.1rem 0 0.75rem;
    font-size: 1.0625rem;
    font-weight: 600;
    line-height: 1.25;
    overflow-wrap: anywhere;
  }

  /* Section labels double as dividers: a hairline, then a small muted label. */
  h3 {
    margin: 0.9rem calc(-1 * var(--pad)) 0.45rem;
    padding: 0.65rem var(--pad) 0;
    border-top: 1px solid var(--border);
    color: var(--muted);
    font-size: 0.75rem;
    font-weight: 500;
    letter-spacing: 0.04em;
  }

  .body > h3:first-child {
    margin-top: 0;
    padding-top: 0;
    border-top: 0;
  }

  .meta {
    margin: 0 0 0.5rem;
    color: var(--muted);
    overflow-wrap: anywhere;
  }

  dl {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 0.3rem 0.75rem;
    margin: 0;
  }

  dt {
    color: var(--muted);
  }

  dd {
    margin: 0;
    text-align: right;
    font-variant-numeric: tabular-nums;
    overflow-wrap: anywhere;
  }

  .render-state {
    margin: 0 0 0.4rem;
    color: var(--warning);
  }

  .flags {
    display: grid;
    gap: 0.3rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .flags li {
    display: flex;
    justify-content: space-between;
    gap: 0.75rem;
    min-width: 0;
  }

  .flags li > span:first-child {
    overflow-wrap: anywhere;
  }

  .flags li > span:last-child {
    flex: none;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }

  /* Present/absent is information, not interaction: use full text weight, not the accent. */
  .flags li > span.yes,
  .render-state.yes {
    color: var(--text);
  }

  /* Statistics: a two-column ledger of figures, no boxes. */
  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.55rem 0.75rem;
  }

  .grid span {
    display: block;
    color: var(--muted);
    font-size: 0.75rem;
  }

  .grid strong {
    display: block;
    font-size: 0.9375rem;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  details {
    margin-top: 0.7rem;
  }

  details summary {
    min-height: 30px;
    display: flex;
    align-items: center;
    color: var(--muted);
    cursor: pointer;
  }

  details summary:hover {
    color: var(--text);
  }

  details .flags {
    margin-top: 0.2rem;
    font-family: var(--mono);
    font-size: 0.75rem;
  }

  .hint {
    margin: 0.6rem 0 0;
    color: var(--muted);
    line-height: 1.5;
  }

  .name-setting {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-height: 30px;
    cursor: pointer;
  }

  input[type='checkbox'] {
    width: 0.95rem;
    height: 0.95rem;
    margin: 0;
    accent-color: var(--accent);
  }

  .players {
    width: 100%;
    margin-top: 0.3rem;
    border-collapse: collapse;
    font-variant-numeric: tabular-nums;
  }

  .players th,
  .players td {
    padding: 0.3rem 0.4rem 0.3rem 0;
    border-bottom: 1px solid var(--border);
    text-align: left;
    vertical-align: top;
  }

  .players th {
    color: var(--muted);
    font-size: 0.75rem;
    font-weight: 500;
  }

  .player-name {
    overflow-wrap: anywhere;
  }

  /* Player roles stay as words after the name, not filled pills. */
  .badge {
    margin-left: 0.35rem;
    color: var(--muted);
    font-size: 0.75rem;
  }

  .warnings {
    margin: 0;
    padding-left: 1.1rem;
    color: var(--muted);
    line-height: 1.45;
  }

  .warnings li + li {
    margin-top: 0.25rem;
  }

  /* A link-like jump to the data tab; warning colour carries the meaning. */
  .warn {
    min-height: 30px;
    margin-top: 0.6rem;
    padding: 0;
    border: 0;
    color: var(--warning);
    background: transparent;
    font: inherit;
    text-decoration: underline;
    text-decoration-color: color-mix(in srgb, var(--warning) 45%, transparent);
    text-underline-offset: 0.2em;
    cursor: pointer;
  }

  .warn:hover {
    text-decoration-color: currentColor;
  }

  nav button:focus-visible,
  .warn:focus-visible,
  details summary:focus-visible,
  input:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }

  @media (pointer: coarse) {
    nav button,
    .warn,
    details summary,
    .name-setting,
    .sync-toggle {
      min-height: 44px;
    }
  }
</style>
