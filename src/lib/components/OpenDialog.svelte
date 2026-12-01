<script lang="ts">
import { zh } from '../strings/zh'
import type { WebgpuStatus } from '../webgpu'

let {
  floating,
  phase,
  fileName,
  error,
  webgpu,
  onCancel,
  onRetry,
  onPick,
  onDismiss,
}: {
  floating: boolean
  phase: string
  fileName: string
  error: string
  webgpu: WebgpuStatus
  onCancel: () => void
  onRetry?: () => void
  onPick: () => void
  onDismiss: () => void
} = $props()
</script>

<section class="empty-map" class:floating aria-label={zh.app.title}>
  {#if error}
    <div role="alert"><strong>{zh.open.failed}</strong><p>{fileName} · {error}</p></div>
    <div class="actions">
      {#if onRetry}<button class="tool" type="button" onclick={onRetry}>{zh.open.retry}</button>{/if}
      <button class="tool" type="button" onclick={onPick}>{zh.open.chooseOther}</button>
      {#if floating}<button class="tool" type="button" onclick={onDismiss}>{zh.map.closeDialog}</button>{/if}
    </div>
  {:else if phase}
    <div role="status"><strong>{phase}</strong><p>{fileName}</p></div>
    <button class="tool" type="button" onclick={onCancel}>{zh.map.cancelRebuild}</button>
  {:else}
    <div><strong>{zh.open.dropPrompt}</strong><p>{zh.open.pickerHint}</p></div>
  {/if}
  {#if !floating && webgpu === 'missing'}<p class="warning">{zh.errors.webgpuUnavailable}</p>{/if}
</section>

<style>
  .empty-map {
    position: absolute;
    inset: 52px 0 var(--status-h);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding: 1.5rem;
    text-align: center;
    overflow: auto;
  }
  .floating {
    position: fixed;
    inset: auto auto calc(var(--status-h) + 12px) 50%;
    z-index: 12;
    transform: translateX(-50%);
    width: max-content;
    max-width: calc(100vw - 24px);
    max-height: 42dvh;
    padding: 12px 16px;
    border: 1px solid var(--border);
    background: var(--surface);
  }
  .actions { display: flex; flex-wrap: wrap; justify-content: center; gap: 6px; }
  .empty-map > button, .actions { margin-top: 12px; }
  strong {
    font-size: clamp(1rem, 2vw, 1.3rem);
    font-weight: 500;
  }
  p {
    margin: 0.5rem 0 0;
    color: var(--muted);
    font-size: 0.85rem;
    overflow-wrap: anywhere;
  }
  .warning, [role='alert'] strong {
    color: var(--warning);
  }
</style>
