<script lang="ts">
import { zh } from '../strings/zh'
</script>

<div class="drop-overlay" aria-hidden="true">
  <div class="drop-overlay-card">
    <span class="drop-icon">⇩</span>
    <strong>{zh.open.overlayTitle}</strong>
    <span>{zh.open.overlayHint}</span>
  </div>
</div>

<style>
  .drop-overlay {
    position: fixed;
    inset: 0;
    z-index: 100;
    display: grid;
    place-items: center;
    background: rgb(4 8 12 / 72%);
    backdrop-filter: blur(3px);
    pointer-events: none;
  }

  .drop-overlay-card {
    display: grid;
    justify-items: center;
    gap: 0.35rem;
    padding: 1.4rem 2rem;
    border: 1px dashed var(--accent);
    border-radius: 16px;
    background: rgb(7 11 14 / 92%);
    text-align: center;
  }

  .drop-overlay-card strong {
    font-size: 1.05rem;
  }

  .drop-icon {
    color: var(--accent);
    font-size: 1.9rem;
    line-height: 1;
  }

  .drop-overlay-card span:last-child {
    color: var(--muted);
    font-size: 0.85rem;
  }
</style>
