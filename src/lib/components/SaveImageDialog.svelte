<script lang="ts">
import { onMount } from 'svelte'
import { formatBytes } from '../format'
import {
  type ExportScale,
  type ExportScope,
  exportScales,
  type ImageExporter,
  limitMessage,
  pngFilename,
  savePngFile,
} from '../png-export'
import { zh } from '../strings/zh'

let {
  viewer,
  layer,
  bloom,
  signal,
  onClose,
}: {
  viewer: ImageExporter
  layer: number
  bloom: boolean
  signal: AbortSignal
  onClose: () => void
} = $props()

const t = zh.png
let dialog: HTMLDialogElement
let scope = $state<ExportScope>('view')
let scale = $state<ExportScale>(1)
let busy = $state(false)
let completed = $state(0)
let error = $state('')
let plans = $derived(exportScales.map((value) => viewer.exportPlan(scope, value)))
let plan = $derived(plans[exportScales.indexOf(scale)])
let filename = $derived(pngFilename(layer, scope, scale))

onMount(() => {
  const modal = dialog
  modal.showModal()
  return () => modal.close()
})

function selectScope(value: ExportScope) {
  scope = value
  if (plan.reason) scale = exportScales.find((_, index) => !plans[index].reason) ?? 1
  error = ''
}

async function save() {
  const exportSignal = signal
  if (busy || plan.reason || exportSignal.aborted) return
  busy = true
  error = ''
  completed = 0
  try {
    const saved = await savePngFile(viewer, scope, scale, filename, exportSignal, (count) => {
      completed = count
    })
    if (saved && !exportSignal.aborted) onClose()
  } catch (cause) {
    if (!exportSignal.aborted) error = cause instanceof Error ? cause.message : String(cause)
  } finally {
    busy = false
  }
}
</script>

<dialog bind:this={dialog} aria-labelledby="save-image-title" oncancel={(event) => { event.preventDefault(); onClose() }}>
  <h2 id="save-image-title">{t.title}</h2>
  <fieldset disabled={busy}>
    <legend>{t.scope}</legend>
    <div class="options">
      <label><input type="radio" name="png-scope" checked={scope === 'view'} onchange={() => selectScope('view')} />{t.view}</label>
      <label><input type="radio" name="png-scope" checked={scope === 'full'} onchange={() => selectScope('full')} />{t.full}</label>
    </div>
  </fieldset>
  {#if scope === 'full'}
    <p class="hint">{t.fullScale}{bloom ? ' ' + t.bloom : ''}</p>
  {/if}
  <fieldset disabled={busy}>
    <legend>{t.scale}</legend>
    <div class="options">
      {#each exportScales as value, index (value)}
        <label class:unavailable={!!plans[index].reason}><input type="radio" name="png-scale" checked={scale === value}
          disabled={!!plans[index].reason} onchange={() => { scale = value; error = '' }} />{value}×</label>
      {/each}
    </div>
    {#each plans as option, index (exportScales[index])}
      {#if option.reason}<p class="hint">{exportScales[index]}× · {limitMessage(option.reason)}</p>{/if}
    {/each}
  </fieldset>
  <dl>
    <dt>{t.size}</dt><dd>{plan.width} × {plan.height} px</dd>
    <dt>{t.memory}</dt><dd>{formatBytes(plan.rgbaBytes)}</dd>
    <dt>{t.filename}</dt><dd>{filename}</dd>
  </dl>
  {#if busy}
    <div class="progress" role="status">
      <progress value={completed} max={plan.tiles} aria-label={t.progress}></progress>
      <span>{completed < plan.tiles ? t.tileProgress(completed, plan.tiles) : t.encoding}</span>
    </div>
  {/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <div class="actions">
    <button type="button" onclick={onClose}>{t.cancel}</button>
    <button type="button" class="primary" disabled={busy || !!plan.reason} onclick={save}>{t.export}</button>
  </div>
</dialog>

<style>
  dialog {
    width: min(28rem, calc(100vw - 2rem));
    max-height: calc(100dvh - 2rem);
    overflow: auto;
    padding: 1.35rem;
    border: 1px solid var(--border);
    border-radius: 14px;
    background: var(--surface);
    color: var(--text);
    box-shadow: 0 1rem 4rem rgb(0 0 0 / 45%);
  }
  dialog::backdrop { background: rgb(3 8 11 / 68%); }
  h2 { margin: 0 0 1rem; font-size: 1.2rem; }
  fieldset { margin: 0.8rem 0; padding: 0; border: 0; }
  legend, dt, .hint { color: var(--muted); font-size: 0.85rem; }
  .options, .actions { display: flex; gap: 0.55rem; flex-wrap: wrap; }
  .options { margin-top: 0.35rem; }
  label, button { display: inline-flex; align-items: center; justify-content: center; gap: 0.3rem; min-height: 44px; padding: 0.35rem 0.65rem; border: 1px solid var(--border); border-radius: 7px; background: var(--surface-2); color: var(--text); cursor: pointer; }
  label:has(:checked), .primary { border-color: var(--accent); background: var(--accent-dim); }
  input, progress { accent-color: var(--accent); }
  .unavailable, button:disabled { opacity: 0.55; cursor: default; }
  .hint { margin: 0.3rem 0; }
  dl { display: grid; grid-template-columns: auto 1fr; gap: 0.4rem 1rem; }
  dd { margin: 0; overflow-wrap: anywhere; font-variant-numeric: tabular-nums; }
  .error { color: var(--error); overflow-wrap: anywhere; }
  .progress { display: grid; gap: 0.25rem; font-size: 0.85rem; }
  progress { width: 100%; }
  .actions { margin-top: 1rem; justify-content: flex-end; }
</style>
