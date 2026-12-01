<script lang="ts">
let {
  lightingAvailable,
  lighting,
  onFocus,
  onFit,
  onToggleLighting,
  onPick,
}: {
  lightingAvailable: boolean
  lighting: 'game' | 'unlit'
  onFocus: () => void
  onFit: () => void
  onToggleLighting: () => void
  onPick: () => void
} = $props()
</script>

<div class="map-actions">
  <button type="button" onclick={onFocus}>回到相机</button>
  <button type="button" onclick={onFit}>整层</button>
  {#if lightingAvailable}
    <button type="button" onclick={onToggleLighting}>
      {lighting === 'game' ? '无光照' : '光照'}
    </button>
  {/if}
  <button type="button" onclick={onPick}>换文件</button>
</div>

<style>
  .map-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
    justify-content: flex-end;
    pointer-events: auto;
  }

  .map-actions button {
    padding: 0.34rem 0.62rem;
    border: 1px solid var(--border);
    border-radius: 9px;
    color: var(--text);
    background: rgb(7 11 14 / 76%);
    font-size: 0.78rem;
    cursor: pointer;
    backdrop-filter: blur(6px);
  }

  .map-actions button:hover {
    border-color: var(--accent);
    color: var(--accent);
  }

  @media (max-width: 760px) {
    .map-actions button {
      padding: 0.3rem 0.5rem;
    }
  }
</style>
