<script lang="ts">
import type { ViewerStats } from '../../types'
import type { ViewSettings } from '../generated/ViewSettings'
import type { WallholeMode } from '../generated/WallholeMode'
import type { WwmrMode } from '../generated/WwmrMode'
import {
  applyPreset,
  PRESET_LABELS,
  type PresetKey,
  presetState,
  resetViewSettings,
  setLiquidSettle,
  updateViewSettings,
  viewSettings,
} from '../stores/view-settings.svelte'
import { zh } from '../strings/zh'

let { stats, onClose, client }: { stats: ViewerStats; onClose: () => void; client: boolean } =
  $props()

const presetOptions = Object.entries(PRESET_LABELS)

function getPresetSelection(): PresetKey | 'custom' {
  return presetState.custom ? 'custom' : (presetState.activePreset ?? 'game')
}

function selectPreset(key: PresetKey | 'custom' | undefined) {
  if (key && key !== 'custom') applyPreset(key)
}

const GROUPS = Object.entries(zh.display.groups)

let query = $state('')

function groupTypes(id: string) {
  return Object.entries(stats.scene.type_counts)
    .filter(([key]) => key.startsWith(`${id}/`))
    .map(([key, count]) => ({ key, name: key.slice(id.length + 1), count }))
    .sort((a, b) => b.count - a.count)
}

let filteredGroups = $derived.by(() => {
  const needle = query.trim().toLowerCase()
  return GROUPS.map(([id, label]) => {
    const types = groupTypes(id)
    const match =
      needle.length === 0 ||
      label.toLowerCase().includes(needle) ||
      types.some((type) => type.name.toLowerCase().includes(needle))
    return { id, label, types, count: stats.scene.group_counts[id] ?? 0, match }
  }).filter((group) => group.match)
})

let specialRows = $derived.by(() => {
  const needle = query.trim().toLowerCase()
  const rows = [
    {
      id: 'terrain',
      label: zh.display.special.terrain,
      count: stats.scene.block_instances,
      on: viewSettings.terrain,
    },
    {
      id: 'background',
      label: zh.display.special.backgroundWalls,
      count: stats.scene.background_instances,
      on: viewSettings.backgroundWalls,
    },
    {
      id: 'liquids',
      label: zh.map.liquids,
      count: stats.scene.liquid_instances,
      on: viewSettings.liquids.enabled,
    },
    {
      id: 'lights',
      label: zh.display.special.lights,
      count: stats.scene.lights + stats.scene.volume_lights,
      on: viewSettings.lights,
    },
  ]
  return needle.length === 0 ? rows : rows.filter((row) => row.label.includes(needle))
})

function groupOn(id: string): boolean {
  return viewSettings.groups[id] ?? true
}

function groupPartial(id: string): boolean {
  const types = groupTypes(id)
  if (types.length === 0) return false
  return types.some((type) => !(viewSettings.types[type.key] ?? true))
}

function typeOn(key: string): boolean {
  return viewSettings.types[key] ?? true
}

function toggleGroup(id: string, on: boolean) {
  updateViewSettings((settings) => {
    settings.groups[id] = on
    if (on) {
      for (const key of Object.keys(settings.types)) {
        if (key.startsWith(`${id}/`)) delete settings.types[key]
      }
    }
  })
}

function toggleType(key: string, on: boolean) {
  updateViewSettings((settings) => {
    settings.types[key] = on
  })
}

function toggleSpecial(id: string, on: boolean) {
  updateViewSettings((settings) => {
    if (id === 'terrain') settings.terrain = on
    else if (id === 'background') settings.backgroundWalls = on
    else if (id === 'liquids') settings.liquids.enabled = on
    else if (id === 'lights') settings.lights = on
  })
}

function setAll(on: boolean) {
  updateViewSettings((settings) => {
    for (const group of filteredGroups) {
      settings.groups[group.id] = on
      for (const type of group.types) settings.types[type.key] = on
    }
    for (const row of specialRows) {
      if (row.id === 'terrain') settings.terrain = on
      else if (row.id === 'background') settings.backgroundWalls = on
      else if (row.id === 'liquids') settings.liquids.enabled = on
      else if (row.id === 'lights') settings.lights = on
    }
  })
}

function indeterminate(node: HTMLInputElement, value: boolean) {
  node.indeterminate = value
  return {
    update(next: boolean) {
      node.indeterminate = next
    },
  }
}

function hexColor(color: [number, number, number] | null): string {
  const [r, g, b] = color ?? [7, 11, 14]
  return `#${[r, g, b].map((channel) => channel.toString(16).padStart(2, '0')).join('')}`
}

function parseColor(value: string): [number, number, number] {
  const hex = Number.parseInt(value.slice(1), 16)
  return [(hex >> 16) & 255, (hex >> 8) & 255, hex & 255]
}
</script>

<aside class="display-panel" aria-label={zh.display.panelLabel}>
  <header>
    <strong>{zh.display.title}</strong>
    <button type="button" class="close" aria-label={zh.display.closeLabel} onclick={onClose}>×</button>
  </header>

  <div class="preset-row">
    <select aria-label={zh.display.preset.label} bind:value={getPresetSelection, selectPreset}>
      {#if presetState.custom}
        <option value="custom" disabled>
          {presetState.activePreset
            ? `${zh.display.preset.custom}${zh.display.preset.basedOnPrefix} ${PRESET_LABELS[presetState.activePreset]}${zh.display.preset.basedOnSuffix}`
            : zh.display.preset.custom}
        </option>
      {/if}
      {#each presetOptions as [key, label] (key)}
        <option value={key}>{label}</option>
      {/each}
    </select>
    <button type="button" onclick={resetViewSettings}>{zh.display.preset.reset}</button>
  </div>

  <div class="special">
    {#each specialRows as row (row.id)}
      <label class="row">
        <input
          type="checkbox"
          checked={row.on}
          onchange={(event) => toggleSpecial(row.id, event.currentTarget.checked)}
        />
        <span>{row.label}</span>
        <small>{row.count.toLocaleString()}</small>
      </label>
    {/each}
  </div>

  {#if client}
    <div class="source">
      <div class="group-title">{zh.display.source.title}</div>
      <label class="field">
        <select
          aria-label={zh.display.source.title}
          value={viewSettings.objectSource}
          onchange={(event) =>
            updateViewSettings((settings) => {
              settings.objectSource = event.currentTarget.value as ViewSettings['objectSource']
            })}
        >
          <option value="all">{zh.display.source.all}</option>
          <option value="local">{zh.display.source.local}</option>
          <option value="hostSynced">{zh.display.source.hostSynced}</option>
        </select>
      </label>
      <label class="check">
        <input
          type="checkbox"
          checked={viewSettings.hostSyncedOverlay}
          onchange={(event) =>
            updateViewSettings((settings) => {
              settings.hostSyncedOverlay = event.currentTarget.checked
            })}
        />
        {zh.display.source.overlay}
      </label>
    </div>
  {/if}

  <input
    class="search"
    type="search"
    placeholder={zh.display.searchPlaceholder}
    aria-label={zh.display.searchLabel}
    bind:value={query}
  />

  <div class="bulk">
    <button type="button" onclick={() => setAll(true)}>{zh.display.showAll}</button>
    <button type="button" onclick={() => setAll(false)}>{zh.display.hideAll}</button>
  </div>

  <div class="groups">
    {#each filteredGroups as group (group.id)}
      <details>
        <summary>
          <input
            type="checkbox"
            checked={groupOn(group.id)}
            use:indeterminate={groupPartial(group.id)}
            aria-label={`${zh.display.showGroupPrefix}${group.label}`}
            onclick={(event) => event.stopPropagation()}
            onchange={(event) => toggleGroup(group.id, event.currentTarget.checked)}
          />
          <span>{group.label}</span>
          <small>{group.count.toLocaleString()}</small>
        </summary>
        <ul>
          {#each group.types as type (type.key)}
            <li>
              <label class="row">
                <input
                  type="checkbox"
                  checked={typeOn(type.key)}
                  onchange={(event) => toggleType(type.key, event.currentTarget.checked)}
                />
                <span title={type.key}>{type.name}</span>
                <small>{type.count.toLocaleString()}</small>
              </label>
            </li>
          {/each}
        </ul>
      </details>
    {/each}

    <details class="advanced">
      <summary>{zh.display.advanced.title}</summary>
      <div class="advanced-body">
        <label class="field">
          <span>{zh.display.advanced.ambientBoost}</span>
          <input
            type="range"
            min="0"
            max="100"
            step="1"
            value={Math.round(viewSettings.ambientBoost * 100)}
            disabled={viewSettings.lighting === 'unlit'}
            oninput={(event) =>
              updateViewSettings((settings) => {
                settings.ambientBoost = Number(event.currentTarget.value) / 100
              })}
          />
          <small>{Math.round(viewSettings.ambientBoost * 100)}%</small>
          <em>{zh.display.advanced.fullbrightHint}</em>
        </label>

        <label class="field">
          <span>{zh.display.advanced.lightIntensity}</span>
          <input
            type="range"
            min="0"
            max="200"
            step="1"
            value={Math.round(viewSettings.lightIntensity * 100)}
            oninput={(event) =>
              updateViewSettings((settings) => {
                settings.lightIntensity = Number(event.currentTarget.value) / 100
              })}
          />
          <small>{Math.round(viewSettings.lightIntensity * 100)}%</small>
        </label>

        <div class="group-title">{zh.display.advanced.postProcessing}</div>
        <label class="check">
          <input
            type="checkbox"
            checked={viewSettings.post.enabled}
            onchange={(event) =>
              updateViewSettings((settings) => {
                settings.post.enabled = event.currentTarget.checked
              })}
          />
          {zh.display.advanced.postProcessing}
        </label>
        <label class="check indent">
          <input
            type="checkbox"
            checked={viewSettings.post.colorGrading}
            disabled={!viewSettings.post.enabled}
            onchange={(event) =>
              updateViewSettings((settings) => {
                settings.post.colorGrading = event.currentTarget.checked
              })}
          />
          {zh.display.advanced.colorGrading}
        </label>
        <label class="check indent">
          <input
            type="checkbox"
            checked={viewSettings.post.bloom}
            disabled={!viewSettings.post.enabled}
            onchange={(event) =>
              updateViewSettings((settings) => {
                settings.post.bloom = event.currentTarget.checked
              })}
          />
          {zh.display.advanced.bloom}
        </label>
        <label class="field indent">
          <span>{zh.display.advanced.bloomIntensity}</span>
          <input
            type="range"
            min="0"
            max="200"
            step="1"
            value={Math.round(viewSettings.post.bloomIntensity * 100)}
            disabled={!viewSettings.post.enabled || !viewSettings.post.bloom}
            oninput={(event) =>
              updateViewSettings((settings) => {
                settings.post.bloomIntensity = Number(event.currentTarget.value) / 100
              })}
          />
          <small>{Math.round(viewSettings.post.bloomIntensity * 100)}%</small>
        </label>
        <label class="check indent">
          <input
            type="checkbox"
            checked={viewSettings.post.posterize}
            disabled={!viewSettings.post.enabled}
            onchange={(event) =>
              updateViewSettings((settings) => {
                settings.post.posterize = event.currentTarget.checked
              })}
          />
          {zh.display.advanced.posterize}
        </label>
        <label class="field indent">
          <span>{zh.display.advanced.posterizeSteps}</span>
          <input
            type="number"
            min="2"
            max="1024"
            value={viewSettings.post.posterizeSteps ?? 124}
            disabled={!viewSettings.post.enabled || !viewSettings.post.posterize}
            oninput={(event) => {
              const value = Number(event.currentTarget.value)
              if (!Number.isFinite(value)) return
              updateViewSettings((settings) => {
                settings.post.posterizeSteps = Math.max(2, Math.min(1024, Math.round(value)))
              })
            }}
          />
        </label>
        <label class="check indent">
          <input
            type="checkbox"
            checked={viewSettings.post.brightness !== null}
            disabled={!viewSettings.post.enabled}
            onchange={(event) =>
              updateViewSettings((settings) => {
                settings.post.brightness = event.currentTarget.checked ? 0.5 : null
              })}
          />
          {zh.display.advanced.overrideBrightness}
        </label>
        <label class="field indent">
          <span>{zh.display.advanced.brightness}</span>
          <input
            type="range"
            min="0"
            max="100"
            step="1"
            value={Math.round((viewSettings.post.brightness ?? 0.5) * 100)}
            disabled={!viewSettings.post.enabled || viewSettings.post.brightness === null}
            oninput={(event) =>
              updateViewSettings((settings) => {
                settings.post.brightness = Number(event.currentTarget.value) / 100
              })}
          />
          <small>{Math.round((viewSettings.post.brightness ?? 0.5) * 100)}%</small>
        </label>

        <div class="group-title">{zh.map.liquids}</div>
        <label class="check">
          <input
            type="checkbox"
            checked={viewSettings.liquids.settle}
            onchange={(event) => setLiquidSettle(event.currentTarget.checked)}
          />
          {zh.display.advanced.liquidSettle}
        </label>
        <label class="field">
          <span>{zh.display.advanced.liquidShading}</span>
          <select
            value={viewSettings.liquids.shading}
            onchange={(event) =>
              updateViewSettings((settings) => {
                settings.liquids.shading = event.currentTarget.value as 'game' | 'flat'
              })}
          >
            <option value="game">{zh.display.advanced.gameShading}</option>
            <option value="flat">{zh.display.advanced.flatShading}</option>
          </select>
        </label>

        <label class="field">
          <span>{zh.display.advanced.wallhole.label}</span>
          <select
            value={viewSettings.wallhole}
            onchange={(event) =>
              updateViewSettings((settings) => {
                settings.wallhole = event.currentTarget.value as WallholeMode
              })}
          >
            <option value="viewport">{zh.display.advanced.wallhole.viewport}</option>
            <option value="layer">{zh.display.advanced.wallhole.layer}</option>
            <option value="flat">{zh.display.advanced.wallhole.flat}</option>
          </select>
        </label>
        <label class="field">
          <span>{zh.display.advanced.wwmr.label}</span>
          <select
            value={viewSettings.wwmr}
            onchange={(event) =>
              updateViewSettings((settings) => {
                settings.wwmr = event.currentTarget.value as WwmrMode
              })}
          >
            <option value="native">{zh.display.advanced.wwmr.native}</option>
            <option value="perPoint">{zh.display.advanced.wwmr.perPoint}</option>
            <option value="off">{zh.display.advanced.wwmr.off}</option>
          </select>
        </label>

        <div class="group-title">{zh.display.advanced.backgroundAndZoom}</div>
        <label class="check">
          <input
            type="checkbox"
            checked={viewSettings.background.followExport}
            onchange={(event) =>
              updateViewSettings((settings) => {
                settings.background.followExport = event.currentTarget.checked
              })}
          />
          {zh.display.advanced.followExport}
        </label>
        <label class="field">
          <span>{zh.display.advanced.customBackground}</span>
          <input
            type="color"
            value={hexColor(viewSettings.background.color)}
            disabled={viewSettings.background.followExport}
            oninput={(event) =>
              updateViewSettings((settings) => {
                settings.background.color = parseColor(event.currentTarget.value)
              })}
          />
        </label>
        <label class="field">
          <span>{zh.display.advanced.minification}</span>
          <select
            value={viewSettings.minification}
            onchange={(event) =>
              updateViewSettings((settings) => {
                settings.minification = event.currentTarget.value as 'smooth' | 'pixel'
              })}
          >
            <option value="smooth">{zh.display.advanced.smooth}</option>
            <option value="pixel">{zh.display.advanced.pixel}</option>
          </select>
        </label>
      </div>
    </details>
  </div>
</aside>

<style>
  .display-panel {
    position: absolute;
    top: 4.1rem;
    right: 0.75rem;
    bottom: 4.1rem;
    z-index: 5;
    display: flex;
    flex-direction: column;
    width: min(19rem, calc(100% - 1.5rem));
    border: 1px solid var(--border);
    border-radius: 14px;
    background: rgb(7 11 14 / 92%);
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

  .close:hover {
    color: var(--accent);
  }

  .preset-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 0.35rem;
    padding: 0.4rem 0.6rem;
    border-bottom: 1px solid var(--border);
  }

  .special {
    padding: 0.35rem 0.45rem;
    border-bottom: 1px solid var(--border);
  }

  .source {
    display: grid;
    gap: 0.35rem;
    padding: 0.35rem 0.6rem;
    border-bottom: 1px solid var(--border);
  }

  .source .field {
    grid-template-columns: 1fr;
  }

  .search {
    margin: 0.5rem 0.6rem 0.35rem;
    padding: 0.35rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 8px;
    color: var(--text);
    background: var(--surface);
    font: inherit;
    font-size: 0.8rem;
  }

  .search:focus {
    outline: 1px solid var(--accent);
  }

  .bulk {
    display: flex;
    gap: 0.35rem;
    padding: 0 0.6rem 0.4rem;
  }

  .bulk button {
    flex: 1;
  }

  .preset-row button,
  .bulk button {
    padding: 0.25rem 0.4rem;
    border: 1px solid var(--border);
    border-radius: 7px;
    color: var(--muted);
    background: transparent;
    font-size: 0.75rem;
    cursor: pointer;
  }

  .preset-row button:hover,
  .bulk button:hover {
    border-color: var(--accent);
    color: var(--accent);
  }

  .groups {
    flex: 1;
    overflow: auto;
    padding: 0.2rem 0.45rem 0.6rem;
  }

  details {
    border-bottom: 1px solid color-mix(in srgb, var(--border) 45%, transparent);
  }

  summary {
    display: grid;
    grid-template-columns: auto 1fr auto;
    align-items: center;
    gap: 0.4rem;
    padding: 0.38rem 0.15rem;
    font-size: 0.82rem;
    cursor: pointer;
    list-style: none;
  }

  summary::-webkit-details-marker {
    display: none;
  }

  summary::before {
    content: '▸';
    color: var(--muted);
    font-size: 0.7rem;
  }

  details[open] > summary::before {
    content: '▾';
  }

  summary span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  small {
    color: var(--muted);
    font-family: ui-monospace, 'Cascadia Code', monospace;
    font-size: 0.72rem;
  }

  ul {
    margin: 0 0 0.3rem;
    padding: 0 0 0 1.25rem;
    list-style: none;
  }

  li .row {
    padding: 0.2rem 0.15rem;
    font-size: 0.78rem;
  }

  .row {
    display: grid;
    grid-template-columns: auto 1fr auto;
    align-items: center;
    gap: 0.4rem;
    padding: 0.28rem 0.15rem;
    font-size: 0.8rem;
    cursor: pointer;
  }

  .row span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  input[type='checkbox'] {
    accent-color: var(--accent);
  }

  input[type='search']::-webkit-search-cancel-button {
    filter: invert(1);
  }

  .advanced {
    margin-top: 0.4rem;
    border-top: 1px solid var(--border);
  }

  .advanced > summary {
    display: flex;
    gap: 0.3rem;
    padding: 0.45rem 0.15rem;
    font-size: 0.82rem;
  }

  .advanced-body {
    display: grid;
    gap: 0.4rem;
    padding: 0.2rem 0.15rem 0.6rem;
  }

  .group-title {
    margin-top: 0.35rem;
    color: var(--muted);
    font-size: 0.72rem;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }

  .field {
    display: grid;
    grid-template-columns: 1fr auto;
    align-items: center;
    gap: 0.15rem 0.5rem;
    font-size: 0.79rem;
  }

  .field span {
    color: var(--text);
  }

  .field input[type='range'] {
    grid-column: 1 / -1;
    width: 100%;
    accent-color: var(--accent);
  }

  .field small {
    justify-self: end;
  }

  .field em {
    grid-column: 1 / -1;
    color: var(--muted);
    font-size: 0.68rem;
    font-style: normal;
  }

  .preset-row select,
  .field select,
  .field input[type='number'],
  .field input[type='color'] {
    min-width: 5.5rem;
    padding: 0.18rem 0.3rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    color: var(--text);
    background: var(--surface);
    font: inherit;
    font-size: 0.76rem;
  }

  .preset-row select {
    min-width: 0;
  }

  .field input[type='color'] {
    width: 3.2rem;
    min-width: 3.2rem;
    padding: 0.1rem;
  }

  .check {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    font-size: 0.79rem;
    cursor: pointer;
  }

  .check.indent {
    padding-left: 1.1rem;
  }

  .indent {
    margin-left: 1.1rem;
  }

  @media (max-width: 760px) {
    .display-panel {
      top: 3.4rem;
      right: 0.5rem;
      bottom: 3.4rem;
      width: calc(100% - 1rem);
    }
  }
</style>
