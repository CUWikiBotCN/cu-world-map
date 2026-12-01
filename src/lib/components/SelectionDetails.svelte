<script lang="ts">
import type { ExportNames, ExportSummary, PickResult } from '../../types'
import {
  type ComponentRecord,
  type InspectionData,
  type Json,
  paintPreview,
  readObject,
} from '../inspection'
import { nameSource, objectGroupLabel, pickedName, worldFluidLabel } from '../object-labels'
import { viewSettings } from '../stores/view-settings.svelte'
import { zh } from '../strings/zh'
import JsonFields from './JsonFields.svelte'
import SyncCellDetails from './SyncCellDetails.svelte'

let {
  selection,
  names,
  data,
  size,
  solo,
  onSolo,
  onLocate,
  onWarnings,
}: {
  names?: ExportNames | null
  selection: PickResult
  data?: InspectionData
  size: ExportSummary['size']
  solo: string | null
  onSolo: (key: string) => void
  onLocate: (x: number, y: number) => void
  onWarnings: (message?: string) => void
} = $props()
const t = zh.selection
let hitIndex = $state(0)
const hit = $derived(selection.objects[hitIndex])
const item = $derived(hit && data ? readObject(data, hit.id) : null)
const block = $derived(selection.block)
const cell = $derived(block ? block.x * size.height + block.y : -1)
const code = $derived(data?.xform[cell] ?? 0)
const liquidName = $derived(
  block
    ? worldFluidLabel(
        block.liquid,
        block.fluid_value,
        names,
        data?.fluidNames.get(block.fluid_value),
      )
    : '',
)
const fluidSource = $derived(nameSource(names, names?.fluids.get(String(block?.fluid_value))))
const objectSource = $derived(
  nameSource(names, hit && data?.objectNames.instances.get(hit.id)?.[1]),
)
const liquid = $derived(data?.liquids.find((row) => row.fluid_value === block?.fluid_value))
let copyStatus = $state('')
const coords = $derived<[number, number] | null>(
  hit ? [item?.position?.[0] ?? hit.x, item?.position?.[1] ?? hit.y] : null,
)
async function copy(x: number, y: number) {
  const text = `${x}, ${y}`
  try {
    await navigator.clipboard.writeText(text)
    copyStatus = t.copied
  } catch {
    copyStatus = text
  }
}
function preview(node: HTMLCanvasElement, sprite: string) {
  if (data) paintPreview(node, data, sprite)
}
function display(value: unknown) {
  if (value === undefined || value === null) return '—'
  return typeof value === 'object' ? JSON.stringify(value) : String(value)
}
function componentFields(c: ComponentRecord): string[] {
  if (c.type.endsWith('SpriteRenderer')) return ['sprite', 'color', 'sorting']
  if (c.type.endsWith('LineRenderer')) {
    return [
      'positions',
      'start_width',
      'end_width',
      'start_color',
      'end_color',
      'texture',
      'material',
    ]
  }
  if (c.type.endsWith('Light2D'))
    return ['light_type', 'color', 'intensity', 'inner_radius', 'outer_radius']
  if (c.type.includes('TextMeshPro') || c.type.includes('TMP_')) return ['text']
  return []
}
</script>
{#if block}
  <div class="card">
    <span class="eyebrow">{zh.inspector.block} · {block.x}, {block.y}</span>
    <strong>{block.block_name}{block.block_name === `#${block.block_id}` ? t.unnamed : ''}</strong><span>id {block.block_id}{liquidName ? ` · ${liquidName}` : ''}</span>
    <div>{t.chunk} {Math.floor(block.x/size.chunk_size)}, {Math.floor(block.y/size.chunk_size)}</div>
    {#if data}
      <div>{t.transform} {code & 128 ? t.matrix : `${(code & 3)*90}°`}{code & 4 ? ` · ${t.mirrored}` : ''} · {t.damage} {display(data.damage.get(`${block.x},${block.y}`) ?? 0)}</div>
      {#if code & 128}<details><summary>{t.matrix}</summary><JsonFields value={data.matrices.get(`${block.x},${block.y}`) ?? null}/></details>{/if}
      <details><summary>block_info</summary><JsonFields value={data.palette[block.block_id]?.block_info ?? null} /></details>
      {#if fluidSource}<small>{fluidSource}</small>{/if}
      {#if liquid}<details><summary>{zh.map.liquids} · {block.fluid_value}</summary><JsonFields value={liquid} /></details>{/if}
    {/if}
    <button onclick={()=>copy(block.x,block.y)}>{t.copyCell}</button>
  </div>
{:else}<p>{zh.inspector.noBlock}</p>{/if}
{#if selection.sync && viewSettings.syncOverlay}<div class="card"><SyncCellDetails cell={selection.sync}/></div>{/if}
{#if hit}
  {#if selection.objects.length>1}<label>{t.hits}
    <select bind:value={hitIndex} onchange={()=>copyStatus=''}>{#each selection.objects as o, index}<option value={index}>{names ? pickedName(o, names, data?.objectNames) : o.name} · {o.id}</option>{/each}</select></label>{/if}
  <div class="card">
    <span class="eyebrow">{objectGroupLabel(hit.group)} · {hit.base_name}</span><strong>{pickedName(hit, names, data?.objectNames)}</strong>
    {#if objectSource}<small>{objectSource}</small>{/if}
    <span>{hit.name} · id {hit.id}{coords ? ` · ${coords.join(', ')}` : ''}</span>
    {#if item}<dl>{#each Object.entries(t.fields) as [key,label]}{#if item[key]!==undefined}<dt>{label}</dt><dd>{display(item[key])}</dd>{/if}{/each}</dl>{/if}
    <div class="actions">
      <button onclick={()=>onSolo(hit.type_key)}>{solo===hit.type_key?zh.display.restoreSolo:zh.display.solo}</button>
      {#if coords}<button onclick={()=>copy(coords![0],coords![1])}>{t.copy}</button><button onclick={()=>onLocate(coords![0],coords![1])}>{t.locate}</button>{/if}
    </div>
    {#each item?.components ?? [] as c}
      <details>
        <summary>{c.type.split('.').at(-1)}{c.enabled === undefined ? '' : c.enabled ? t.enabled : t.disabled}</summary>
        <dl>
          {#each componentFields(c) as key}
            {#if c[key] !== undefined}
              <dt>{t.componentFields[key as keyof typeof t.componentFields]}</dt>
              <dd>{key === 'positions' && Array.isArray(c.positions) ? c.positions.length : display(c[key])}</dd>
            {/if}
          {/each}
        </dl>
        {#if c.sprite && data}
          {#if data.regions.has(c.sprite)}
            {#key c.sprite}
              <canvas class="preview" use:preview={c.sprite} aria-label={t.texture}></canvas>
            {/key}
          {:else}
            <button onclick={() => onWarnings(`${t.missing} · ${c.sprite}`)}>{t.missing} · {zh.inspector.warnings}</button>
          {/if}
          {#if data.runtimeSprites.has(c.sprite)}<small>{t.runtime}</small>{/if}
        {:else if c.type.endsWith('SpriteRenderer')}
          <button onclick={() => onWarnings(t.missing)}>{t.missing} · {zh.inspector.warnings}</button>
        {/if}
        <details><summary>{t.raw}</summary><JsonFields value={c as Json} /></details>
      </details>
    {/each}
  </div>
{/if}
{#if copyStatus}<p role="status">{copyStatus}</p>{/if}
<style>
  .card { display:grid; gap:6px; padding:10px 0; border-block-end:1px solid var(--border); overflow-wrap:anywhere; }
  .eyebrow,dt { color:var(--muted); }
  dl {display:grid; grid-template-columns:auto minmax(0,1fr);gap:3px 9px;margin:0;}
  dd {margin:0;}
  select,button {color:var(--text);background:var(--surface-2);border:1px solid var(--border);padding:4px 7px;font:inherit;}
  .actions {display:flex; flex-wrap:wrap;gap:4px;}
  .preview {display:block;object-fit:contain;width:auto;height:auto;max-width:100%;max-height:110px;image-rendering:pixelated;}
</style>
