<script lang="ts">
import type { ExportNames, ViewerStats } from '../../types'
import type { ViewSettings } from '../generated/ViewSettings'
import type { WallholeMode } from '../generated/WallholeMode'
import type { WwmrMode } from '../generated/WwmrMode'
import type { ObjectNameIndex } from '../object-labels'
import { objectGroups, setGroupResults } from '../object-search'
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

let {
  stats,
  names,
  nameIndex,
  client,
  query = $bindable(''),
  onSearch,
  solo,
  onSolo,
}: {
  stats: ViewerStats
  names?: ExportNames | null
  nameIndex?: ObjectNameIndex
  client: boolean
  query?: string
  solo: string | null
  onSolo: (key: string | null) => void
  onSearch: (keys: string[]) => void
} = $props()

const presetOptions = Object.entries(PRESET_LABELS)

function getPresetSelection(): PresetKey | 'custom' {
  return presetState.custom ? 'custom' : (presetState.activePreset ?? 'game')
}

function selectPreset(key: PresetKey | 'custom' | undefined) {
  if (solo) onSolo(null)
  if (key && key !== 'custom') applyPreset(key)
}

const filteredGroups = $derived(
  objectGroups(stats.scene.type_counts, stats.scene.group_counts, query, names, nameIndex),
)

$effect(() => {
  onSearch(
    query.trim() ? filteredGroups.flatMap((group) => group.types.map((type) => type.key)) : [],
  )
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

let soloDialog: HTMLDialogElement
let menuKey = $state('')
let menuLabel = $state('')

function openRowMenu(event: MouseEvent, key: string, label: string) {
  event.stopPropagation()
  event.preventDefault()
  menuKey = key
  menuLabel = label
  soloDialog.showModal()
}

function altSolo(event: MouseEvent) {
  if (!event.altKey || !(event.target instanceof Element)) return
  const key = event.target.closest<HTMLElement>('[data-solo]')?.dataset.solo
  if (!key) return
  event.preventDefault()
  event.stopPropagation()
  onSolo(key)
}

function groupOn(id: string): boolean {
  return solo ? solo.split('/')[0] === id : (viewSettings.groups[id] ?? true)
}

function typeOn(key: string): boolean {
  return solo ? key === solo || key.startsWith(`${solo}/`) : (viewSettings.types[key] ?? true)
}

function toggleGroup(id: string, on: boolean) {
  if (solo) onSolo(null)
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
  if (solo) onSolo(null)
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
  if (solo) {
    onSolo(null)
    if (on) return
  }
  updateViewSettings((settings) => {
    for (const group of filteredGroups) {
      setGroupResults(settings, group, on)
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
  <div class="section preset-row">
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
    <button type="button" class="text-action" onclick={() => { if (solo) onSolo(null); resetViewSettings() }}>{zh.display.preset.reset}</button>
  </div>

  {#if specialRows.length}
    <div class="section">
      {#each specialRows as row (row.id)}
        <label class="row" class:zero={row.count === 0}>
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
  {/if}

  <div class="section">
    <label class="row">
      <input
        type="checkbox"
        checked={viewSettings.objectHover}
        onchange={(event) =>
          updateViewSettings((settings) => {
            settings.objectHover = event.currentTarget.checked
          })}
      />
      <span>{zh.display.objectHover}</span>
    </label>

    {#if client}
      <label class="field source-field">
        <span>{zh.display.source.title}</span>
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
      <label class="row">
        <input
          type="checkbox"
          checked={viewSettings.hostSyncedOverlay}
          onchange={(event) =>
            updateViewSettings((settings) => {
              settings.hostSyncedOverlay = event.currentTarget.checked
            })}
        />
        <span>{zh.display.source.overlay}</span>
      </label>
    {/if}
  </div>

  <div class="section finder">
    <input
      class="search"
      type="search"
      placeholder={zh.display.searchPlaceholder}
      aria-label={zh.display.searchLabel}
      bind:value={query}
    />
    <div class="bulk">
      <button type="button" class="text-action" onclick={() => setAll(true)}>{zh.display.showAll}</button>
      <span class="sep" aria-hidden="true">·</span>
      <button type="button" class="text-action" onclick={() => setAll(false)}>{zh.display.hideAll}</button>
    </div>
  </div>

  <!-- svelte-ignore a11y_no_static_element_interactions a11y_click_events_have_key_events -->
  <div class="groups" onclickcapture={altSolo}>
    {#each filteredGroups as group (group.id)}
      <details open={Boolean(query.trim())}>
        <summary class:zero={group.count === 0} data-solo={group.id}>
          <input
            type="checkbox"
            checked={groupOn(group.id)}
            use:indeterminate={groupOn(group.id) && group.allTypes.some(type => !typeOn(type.key))}
            aria-label={`${zh.display.showGroupPrefix}${group.label}`}
            onclick={(event) => event.stopPropagation()}
            onchange={(event) => toggleGroup(group.id, event.currentTarget.checked)}
          />
          <span>{group.label}</span>
          <small>{group.count.toLocaleString()}</small>
          <button type="button" class="row-menu" aria-label={zh.display.rowMenu(group.label)} onclick={(e) => openRowMenu(e, group.id, group.label)}>⋯</button>
        </summary>
        <ul>
          {#each group.types as type (type.key)}
            <li class="type-entry" data-solo={type.key}>
              <label class="row" class:zero={type.count === 0}>
                <input
                  type="checkbox"
                  checked={typeOn(type.key)}
                  onchange={(event) => toggleType(type.key, event.currentTarget.checked)}
                />
                <span title={[type.baseName, type.aliases[0]].filter(Boolean).join(' · ')}>{type.name}{#if type.currentId} <small>{type.currentId}</small>{/if}</span>
                <small>{type.count.toLocaleString()}</small>
              </label>
              <button type="button" class="row-menu" aria-label={zh.display.rowMenu(type.name)} onclick={(e) => openRowMenu(e, type.key, type.name)}>⋯</button>
            </li>
          {/each}
        </ul>
      </details>
    {/each}

    <details class="advanced">
      <summary><span>{zh.display.advanced.title}</span></summary>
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
  <dialog bind:this={soloDialog} aria-labelledby="row-menu-title">
    <strong id="row-menu-title">{menuLabel}</strong>
    <form method="dialog"><button class="tool" type="submit" onclick={() => onSolo(menuKey)}>{solo === menuKey ? zh.display.restoreSolo : zh.display.solo}</button>
    <button type="submit" class="tool">{zh.map.closeDialog}</button></form>
  </dialog>
</aside>

<style>
  .groups summary[data-solo] { grid-template-columns: var(--box) minmax(0, 1fr) auto 24px var(--chev); }
  .type-entry { display: flex; align-items: center; }
  .type-entry label { flex: 1; min-width: 0; }
  .row-menu { min-width: 24px; border: 0; background: transparent; color: var(--muted); cursor: pointer; }
  .row-menu:hover { color: var(--accent); }
  dialog { border: 1px solid var(--border); color: var(--text); background: var(--surface); }
  dialog form { display: flex; gap: 6px; margin-top: 12px; }

  /* Fills the panel slot from MapPanels. The group list scrolls on its own while there is room;
     on short screens it keeps a minimum height and the whole panel scrolls instead. */
  .display-panel {
    /* One ledger grid for every row: checkbox | label | count | disclosure. Rows without a
       chevron keep the empty column so counts line up in a single right-hand column. */
    --pad: 0.75rem;
    --gap: 0.55rem;
    --box: 0.95rem;
    --chev: 0.7rem;
    --row-h: 30px;
    --ledger: var(--box) minmax(0, 1fr) auto var(--chev);

    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    color: var(--text);
    font-size: 0.8125rem;
    line-height: 1.35;
    color-scheme: dark;
  }

  .section {
    padding: 0.35rem var(--pad);
  }

  .section + .section,
  .section + .groups {
    border-top: 1px solid var(--border);
  }

  /* Preset: the select is the primary control here, reset is a quiet text action. */
  .preset-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: 0.75rem;
    padding-block: 0.55rem;
  }

  .row,
  summary {
    display: grid;
    grid-template-columns: var(--ledger);
    align-items: center;
    column-gap: var(--gap);
    min-height: var(--row-h);
    cursor: pointer;
  }

  .row span,
  summary span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  small {
    color: var(--muted);
    font-size: 0.75rem;
    font-variant-numeric: tabular-nums;
    text-align: right;
  }

  .zero > span {
    color: var(--muted);
  }

  .zero > small {
    opacity: 0.55;
  }

  input[type='checkbox'] {
    width: var(--box);
    height: var(--box);
    margin: 0;
    accent-color: var(--accent);
    cursor: pointer;
  }

  /* Search owns the object section; bulk actions are quiet text beneath it. */
  .finder {
    display: grid;
    gap: 0.15rem;
    padding-block: 0.55rem 0.2rem;
  }

  .search {
    height: 32px;
    padding: 0 0.6rem;
    border: 1px solid transparent;
    border-radius: 4px;
    color: var(--text);
    background: var(--surface-2);
    font: inherit;
  }

  .search::placeholder {
    color: var(--muted);
  }

  .search:hover {
    border-color: var(--border);
  }

  .search:focus-visible {
    border-color: var(--accent);
    outline: none;
  }

  input[type='search']::-webkit-search-cancel-button {
    filter: invert(0.8);
  }

  .bulk {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 0.35rem;
  }

  .sep {
    color: var(--border);
  }

  .text-action {
    min-height: 28px;
    padding: 0 0.15rem;
    border: 0;
    color: var(--muted);
    background: transparent;
    font: inherit;
    font-size: 0.8125rem;
    white-space: nowrap;
    cursor: pointer;
  }

  .text-action:hover {
    color: var(--accent);
  }

  .groups {
    flex: 1 1 auto;
    min-height: 8rem;
    overflow: auto;
    overscroll-behavior: contain;
    padding: 0 var(--pad) 0.6rem;
  }

  summary {
    list-style: none;
    font-size: 0.875rem;
    font-weight: 500;
  }

  summary::-webkit-details-marker {
    display: none;
  }

  /* Disclosure sits in the last ledger column, pointing right when closed. */
  summary::after {
    content: '';
    justify-self: center;
    width: 0.32rem;
    height: 0.32rem;
    border-right: 1.5px solid var(--muted);
    border-bottom: 1.5px solid var(--muted);
    transform: rotate(-45deg);
    transition: transform 120ms ease;
  }

  details[open] > summary::after {
    transform: rotate(45deg);
  }

  summary:hover::after {
    border-color: var(--text);
  }

  ul {
    margin: 0 0 0.35rem;
    /* Type checkboxes line up under the group label, not the group checkbox. */
    padding: 0 0 0 calc(var(--box) + var(--gap));
    list-style: none;
  }

  /* Type rows keep the empty chevron column, so their counts share the group count column. */
  li .row {
    --row-h: 28px;
  }

  /* Advanced: same disclosure row, a section of its own. */
  .advanced {
    margin: 0.4rem calc(-1 * var(--pad)) 0;
    padding: 0 var(--pad);
    border-top: 1px solid var(--border);
  }

  .advanced > summary {
    min-height: 36px;
  }

  .advanced > summary span {
    grid-column: 1 / 4;
  }

  .advanced-body {
    display: grid;
    gap: 0.45rem;
    padding: 0.1rem 0 0.6rem;
  }

  .group-title {
    margin-top: 0.35rem;
    padding-top: 0.55rem;
    border-top: 1px solid var(--border);
    color: var(--muted);
    font-size: 0.75rem;
    letter-spacing: 0.04em;
  }

  /* Settings field: label left, value or control right, slider on its own line. */
  .field {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: 0.2rem 0.75rem;
  }

  .field small {
    grid-row: 1;
    grid-column: 2;
  }

  .field input[type='range'] {
    grid-column: 1 / -1;
    width: 100%;
    margin: 0;
    accent-color: var(--accent);
  }

  .field em {
    grid-column: 1 / -1;
    color: var(--muted);
    font-size: 0.75rem;
    font-style: normal;
  }

  .source-field {
    min-height: var(--row-h);
    padding-left: calc(var(--box) + var(--gap));
  }

  select,
  .field input[type='number'],
  .field input[type='color'] {
    min-width: 5.5rem;
    height: 30px;
    padding: 0 0.4rem;
    border: 1px solid transparent;
    border-radius: 4px;
    color: var(--text);
    background: var(--surface-2);
    font: inherit;
    cursor: pointer;
  }

  .preset-row select {
    min-width: 0;
    height: 32px;
    font-weight: 500;
  }

  .field input[type='number'] {
    width: 5.5rem;
    cursor: text;
    font-variant-numeric: tabular-nums;
  }

  .field input[type='color'] {
    width: 3rem;
    min-width: 3rem;
    padding: 0.2rem;
  }

  select:hover,
  .field input:is([type='number'], [type='color']):hover {
    border-color: var(--border);
  }

  input:disabled,
  select:disabled {
    cursor: default;
    opacity: 0.5;
  }

  .field:has(:disabled) > span,
  .check:has(:disabled) {
    color: var(--muted);
    cursor: default;
  }

  .check {
    display: flex;
    align-items: center;
    gap: var(--gap);
    min-height: 28px;
    cursor: pointer;
  }

  .indent {
    padding-left: calc(var(--box) + var(--gap));
  }

  select:focus-visible,
  .text-action:focus-visible,
  summary:focus-visible,
  input:focus-visible:not(.search) {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }

  @media (pointer: coarse) {
    .display-panel {
      --row-h: 44px;
      --box: 1.1rem;
    }

    li .row {
      --row-h: 44px;
    }

    .search,
    select,
    .preset-row select,
    .field input[type='number'],
    .field input[type='color'] {
      height: 44px;
    }

    .text-action,
    .check {
      min-height: 44px;
    }
  }
</style>
