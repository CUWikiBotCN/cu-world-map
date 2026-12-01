<script lang="ts">
import { zh } from '../strings/zh'

let {
  orientation,
  onZoomIn,
  onZoomOut,
  onFit,
  onFocus,
}: {
  orientation: 'vertical' | 'horizontal'
  onZoomIn: () => void
  onZoomOut: () => void
  onFit: () => void
  onFocus: () => void
} = $props()
</script>

<!-- The single map navigation rail: zoom about the view centre, whole layer, export camera. -->
<div class="rail" class:horizontal={orientation === 'horizontal'} role="group" aria-label={zh.zoom.railLabel}>
  <button type="button" aria-label={zh.zoom.zoomIn} title={zh.zoom.zoomIn} onclick={onZoomIn}>
    <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 3v10M3 8h10" /></svg>
  </button>
  <button type="button" aria-label={zh.zoom.zoomOut} title={zh.zoom.zoomOut} onclick={onZoomOut}>
    <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 8h10" /></svg>
  </button>
  <span class="rule" aria-hidden="true"></span>
  <button type="button" aria-label={zh.zoom.fitLayer} title={zh.zoom.fitLayer} onclick={onFit}>
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path d="M2.5 6V2.5H6M10 2.5h3.5V6M13.5 10v3.5H10M6 13.5H2.5V10" />
    </svg>
  </button>
  <button type="button" aria-label={zh.zoom.focusCamera} title={zh.zoom.focusCamera} onclick={onFocus}>
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <rect x="3.5" y="4.5" width="9" height="7" />
      <path d="M8 1.5v3M8 11.5v3M1 8h2.5M12.5 8H15" />
    </svg>
  </button>
</div>

<style>
  .rail {
    display: flex;
    flex-direction: column;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
    box-shadow: 0 6px 18px rgb(0 0 0 / 35%);
    overflow: hidden;
  }

  .rail.horizontal {
    flex-direction: row;
  }

  button {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    padding: 0;
    border: 0;
    color: var(--text);
    background: transparent;
    cursor: pointer;
  }

  button + button {
    border-top: 1px solid color-mix(in srgb, var(--border) 60%, transparent);
  }

  .horizontal button + button {
    border-top: 0;
    border-left: 1px solid color-mix(in srgb, var(--border) 60%, transparent);
  }

  button:hover {
    color: var(--accent);
    background: var(--surface-2);
  }

  button:active {
    background: var(--accent-dim);
  }

  button:focus-visible {
    position: relative;
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }

  svg {
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-linecap: square;
    stroke-width: 1.5;
  }

  .rule {
    flex: none;
    height: 3px;
    background: var(--border);
  }

  .horizontal .rule {
    width: 3px;
    height: auto;
  }

  .rule + button {
    border-top: 0;
    border-left: 0;
  }

  @media (pointer: coarse) {
    button {
      width: 44px;
      height: 44px;
    }
  }
</style>
