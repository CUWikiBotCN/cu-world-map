<script lang="ts">
import { zh } from '../strings/zh'
import type { WebgpuStatus } from '../webgpu'

let {
  busy,
  fileName,
  error,
  webgpu,
}: { busy: boolean; fileName: string; error: string; webgpu: WebgpuStatus } = $props()
</script>

<section class="empty-map" aria-label={zh.app.title}>
  {#if error}
    <div role="alert"><strong>{zh.open.failed}</strong><p>{error}</p></div>
  {:else if busy}
    <div role="status"><strong>{zh.open.reading}</strong><p>{fileName}</p></div>
  {:else}
    <div><strong>{zh.open.dropPrompt}</strong><p>{zh.open.pickerHint}</p></div>
  {/if}
  {#if webgpu === 'missing'}<p class="warning">{zh.errors.webgpuUnavailable}</p>{/if}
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
