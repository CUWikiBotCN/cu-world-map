<script lang="ts">
import { zh } from '../strings/zh'

let { busy, onPick }: { busy: boolean; onPick: () => void } = $props()
</script>

<header class="map-band">
  <h1>{zh.app.title}</h1>
  <button type="button" class="tool" disabled={busy} onclick={onPick}>{zh.map.openFile}</button>
</header>

<style>
  h1 {
    margin: auto 16px;
    color: var(--text);
    font-size: 1.12rem;
    font-weight: 600;
  }
  button.tool {
    margin: auto 12px auto auto;
    border-color: var(--accent);
    background: var(--accent);
    color: #1b1407;
  }
  button.tool:hover:not(:disabled) {
    background: #ecbd6c;
  }
  button:focus-visible {
    outline: 2px solid var(--text);
    outline-offset: 2px;
  }
</style>
