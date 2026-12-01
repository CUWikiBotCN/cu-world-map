<script lang="ts">
import type { ViewerStats } from '../../types'
import { updateViewSettings, viewSettings } from '../stores/view-settings.svelte'

let { stats, onClose }: { stats: ViewerStats; onClose: () => void } = $props()

const GROUPS = [
  { id: 'players', label: '玩家' },
  { id: 'creatures', label: '生物' },
  { id: 'items', label: '物品' },
  { id: 'containers', label: '箱子与容器' },
  { id: 'facilities', label: '设施' },
  { id: 'dangers', label: '陷阱与危险' },
  { id: 'plants', label: '植物' },
  { id: 'crystals', label: '晶体与矿物' },
  { id: 'corpses', label: '尸体' },
  { id: 'traders', label: '商人' },
  { id: 'notes', label: '笔记与文字' },
  { id: 'scenery', label: '场景装饰' },
  { id: 'other', label: '其他' },
] as const

let query = $state('')

function groupTypes(id: string) {
  return Object.entries(stats.scene.type_counts)
    .filter(([key]) => key.startsWith(`${id}/`))
    .map(([key, count]) => ({ key, name: key.slice(id.length + 1), count }))
    .sort((a, b) => b.count - a.count)
}

let filteredGroups = $derived.by(() => {
  const needle = query.trim().toLowerCase()
  return GROUPS.map((group) => {
    const types = groupTypes(group.id)
    const match =
      needle.length === 0 ||
      group.label.toLowerCase().includes(needle) ||
      types.some((type) => type.name.toLowerCase().includes(needle))
    return { ...group, types, count: stats.scene.group_counts[group.id] ?? 0, match }
  }).filter((group) => group.match)
})

let specialRows = $derived.by(() => {
  const needle = query.trim().toLowerCase()
  const rows = [
    { id: 'terrain', label: '地形', count: stats.scene.block_instances, on: viewSettings.terrain },
    {
      id: 'background',
      label: '背景墙',
      count: stats.scene.background_instances,
      on: viewSettings.backgroundWalls,
    },
    {
      id: 'liquids',
      label: '液体',
      count: stats.scene.liquid_instances,
      on: viewSettings.liquids.enabled,
    },
    {
      id: 'lights',
      label: '光源',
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
</script>

<aside class="display-panel" aria-label="显示面板">
  <header>
    <strong>显示</strong>
    <button type="button" class="close" aria-label="收起显示面板" onclick={onClose}>×</button>
  </header>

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

  <input
    class="search"
    type="search"
    placeholder="搜索分组或类型…"
    aria-label="搜索分组或类型"
    bind:value={query}
  />

  <div class="bulk">
    <button type="button" onclick={() => setAll(true)}>全部显示</button>
    <button type="button" onclick={() => setAll(false)}>全部隐藏</button>
  </div>

  <div class="groups">
    {#each filteredGroups as group (group.id)}
      <details>
        <summary>
          <input
            type="checkbox"
            checked={groupOn(group.id)}
            use:indeterminate={groupPartial(group.id)}
            aria-label={`显示${group.label}`}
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

  .special {
    padding: 0.35rem 0.45rem;
    border-bottom: 1px solid var(--border);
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
    padding: 0.25rem 0.4rem;
    border: 1px solid var(--border);
    border-radius: 7px;
    color: var(--muted);
    background: transparent;
    font-size: 0.75rem;
    cursor: pointer;
  }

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

  @media (max-width: 760px) {
    .display-panel {
      top: 3.4rem;
      right: 0.5rem;
      bottom: 3.4rem;
      width: calc(100% - 1rem);
    }
  }
</style>
