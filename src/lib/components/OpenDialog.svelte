<script lang="ts">
import { zh } from '../strings/zh'

let {
  busy,
  fileName,
  dropActive,
  onPick,
}: {
  busy: boolean
  fileName: string
  dropActive: boolean
  onPick: () => void
} = $props()

function onKeydown(event: KeyboardEvent) {
  if (event.key === 'Enter' || event.key === ' ') {
    event.preventDefault()
    onPick()
  }
}
</script>

<div
  class="dropzone"
  class:dragging={dropActive}
  class:busy
  role="button"
  tabindex="0"
  aria-label={zh.open.pickerLabel}
  onclick={onPick}
  onkeydown={onKeydown}
>
  <span class="drop-icon" aria-hidden="true">{busy ? '◌' : '⇩'}</span>
  <strong>{busy ? zh.open.reading : zh.open.dropPrompt}</strong>
  <span class="drop-hint">{zh.open.pickerHint}</span>
  {#if fileName}
    <small>{fileName}</small>
  {/if}
</div>

<style>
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
</style>
