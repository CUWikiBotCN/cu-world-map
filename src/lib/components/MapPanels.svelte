<script lang="ts">
import { type Snippet, tick } from 'svelte'
import {
  closeSheet,
  fitPanelWidths,
  initialPanelLayout,
  type LayoutMode,
  openPanel,
  type PanelId,
  type PanelLayout,
  panelVisible,
  panelWidthBounds,
  resizePanel,
  type SheetHeights,
  saveDesktopPanels,
  showSelection as selectionLayout,
  sheetHeights,
  snapSheet,
  tapSheetHandle,
  togglePanel,
  toggleSheetSize,
  WIDE_MIN_WIDTH,
} from '../panel-layout'
import { zh } from '../strings/zh'

let {
  mode,
  display,
  inspector,
  rail,
}: {
  mode: LayoutMode
  display: Snippet
  inspector: Snippet
  /** Map navigation rail; docked here because its position depends on the panels. */
  rail: Snippet
} = $props()

const PANELS: { id: PanelId; label: string; resizeLabel: string }[] = [
  { id: 'display', label: zh.display.title, resizeLabel: zh.panels.resizeDisplay },
  { id: 'inspector', label: zh.inspector.title, resizeLabel: zh.panels.resizeInspector },
]
/** Movement (px) below which a handle press counts as a tap rather than a drag. */
const TAP_SLOP = 6
const RESIZE_STEP = 16
const RAIL_GAP = 12

let layout = $state(initialPanelLayout())
let viewportWidth = $state(globalThis.innerWidth ?? WIDE_MIN_WIDTH)
let sheetBar = $state<HTMLElement>()
let railDock: HTMLElement
let panels = $state<Record<PanelId, HTMLElement | undefined>>({
  display: undefined,
  inspector: undefined,
})
let heads = $state<Record<PanelId, HTMLButtonElement | undefined>>({
  display: undefined,
  inspector: undefined,
})
let tabs = $state<Record<PanelId, HTMLButtonElement | undefined>>({
  display: undefined,
  inspector: undefined,
})
/** Live drawer content height while the portrait handle is dragged; null otherwise. */
let dragHeight = $state<number | null>(null)
let sheetDrag: {
  pointerId: number
  startY: number
  startHeight: number
  lastY: number
  lastTime: number
  velocity: number
  moved: boolean
  heights: SheetHeights
  before: PanelLayout
} | null = null
let widthDrag: {
  id: PanelId
  pointerId: number
  startX: number
  startWidth: number
  before: PanelLayout
} | null = null

const sheetOpen = $derived(layout.sheet !== 'closed')
const widths = $derived(fitPanelWidths(layout, viewportWidth))
/** Wide: the rail sits just left of an open inspector (and its outside resize handle). */
const railRight = $derived(
  mode === 'wide' && layout.inspectorOpen ? `${widths.inspector + RAIL_GAP + 11}px` : undefined,
)

$effect(() => {
  const update = () => {
    viewportWidth = window.innerWidth
  }
  window.addEventListener('resize', update)
  return () => window.removeEventListener('resize', update)
})

// A mode change mid-gesture removes its handle; abandon the gesture instead of applying it.
$effect(() => {
  if (mode !== 'portrait' && sheetDrag) cancelSheetDrag()
  if (mode !== 'wide' && widthDrag) {
    layout = widthDrag.before
    widthDrag = null
  }
})

/** A map tap selected something: show the inspector without taking focus from the map. */
export function showSelection() {
  layout = selectionLayout(layout, mode)
}

export function dismissInspector() {
  if (!visible('inspector')) return false
  layout = togglePanel(layout, mode, 'inspector')
  return true
}

/** The layer title or warning badge asked for the inspector; focus stays on that button. */
export function openInspector() {
  layout = openPanel(layout, mode, 'inspector')
}

/** Trim docked tools from the band-to-status region only when navigation is requested. */
export function navigationBounds(left: number, top: number, right: number, bottom: number) {
  const rail = railDock.getBoundingClientRect()
  if (mode === 'portrait' && sheetBar) {
    // Use the destination stop even when the bar is still animating toward it.
    const height =
      dragHeight ?? currentSheetHeight(sheetHeights(window.innerHeight, sheetBar.offsetHeight))
    bottom -= height + sheetBar.offsetHeight + rail.height + 8
  } else if (mode === 'landscape' && sheetBar) {
    left = Math.max(left, rail.right)
    const bar = sheetBar.getBoundingClientRect()
    if (sheetOpen) right = Math.min(right, bar.left)
    else top = Math.max(top, bar.bottom)
  } else {
    right = Math.min(right, rail.left)
    for (const { id } of PANELS) {
      const panel = panels[id]
      if (!panel) continue
      const bounds = panel.getBoundingClientRect()
      if (!visible(id)) top = Math.max(top, bounds.bottom)
      else if (id === 'display') {
        left = Math.max(
          left,
          panel.querySelector('.resizer')?.getBoundingClientRect().right ?? bounds.right,
        )
      } else right = Math.min(right, bounds.left)
    }
  }
  return { left, top, right, bottom }
}

function visible(id: PanelId): boolean {
  return panelVisible(layout, mode, id)
}

function toggle(id: PanelId) {
  layout = togglePanel(layout, mode, id)
  if (mode === 'wide') saveDesktopPanels(layout)
}

function toggleFor(id: PanelId): HTMLButtonElement | undefined {
  return mode === 'wide' ? heads[id] : tabs[id]
}

function ownerOf(element: Element): PanelId | null {
  for (const { id } of PANELS) {
    if (panels[id]?.contains(element) || tabs[id] === element) return id
  }
  // Size and close buttons belong to whichever panel the drawer currently shows.
  if (sheetBar?.contains(element)) return layout.tab
  return null
}

// Hiding a panel or a drawer control (toggle, close, size, drag, map tap, rotation) must not drop
// keyboard focus onto <body>: note who owned focus before the DOM changes and hand it to that
// panel's toggle if the focused element vanished.
$effect.pre(() => {
  void layout
  void mode
  const active = document.activeElement
  if (!(active instanceof HTMLElement)) return
  const owner = ownerOf(active)
  if (!owner) return
  void tick().then(() => {
    const now = document.activeElement
    if (now !== active && now !== document.body && now !== null) return
    if (active.isConnected && active.getClientRects().length > 0) return
    toggleFor(owner)?.focus({ preventScroll: true })
  })
})

function currentSheetHeight(heights: SheetHeights): number {
  if (layout.sheet === 'full') return heights.full
  if (layout.sheet === 'compact') return heights.compact
  return 0
}

function onHandleDown(event: PointerEvent) {
  if (sheetDrag || mode !== 'portrait' || !event.isPrimary || event.button !== 0) return
  event.preventDefault()
  const heights = sheetHeights(window.innerHeight, sheetBar?.offsetHeight ?? 0)
  sheetDrag = {
    pointerId: event.pointerId,
    startY: event.clientY,
    startHeight: currentSheetHeight(heights),
    lastY: event.clientY,
    lastTime: event.timeStamp,
    velocity: 0,
    moved: false,
    heights,
    before: layout,
  }
  ;(event.currentTarget as HTMLElement).setPointerCapture(event.pointerId)
}

function onHandleMove(event: PointerEvent) {
  const drag = sheetDrag
  if (!drag || event.pointerId !== drag.pointerId) return
  const rise = drag.startY - event.clientY
  if (!drag.moved) {
    if (Math.abs(rise) < TAP_SLOP) return
    drag.moved = true
    // Dragging up from closed reveals the current tab while it grows.
    if (layout.sheet === 'closed') layout = { ...layout, sheet: 'compact' }
  }
  const elapsed = event.timeStamp - drag.lastTime
  if (elapsed > 0) {
    const speed = (drag.lastY - event.clientY) / elapsed
    drag.velocity = drag.velocity * 0.3 + speed * 0.7
  }
  drag.lastY = event.clientY
  drag.lastTime = event.timeStamp
  dragHeight = Math.min(drag.heights.full, Math.max(0, drag.startHeight + rise))
}

function onHandleUp(event: PointerEvent) {
  const drag = sheetDrag
  if (!drag || event.pointerId !== drag.pointerId) return
  sheetDrag = null
  const height = dragHeight ?? drag.startHeight
  dragHeight = null
  releaseCapture(event)
  // Taps and drags are decided here only (no click handler), so one press is one action.
  if (!drag.moved) {
    layout = tapSheetHandle(layout)
    return
  }
  // A stale velocity from a pause before release should not count as a flick.
  const velocity = event.timeStamp - drag.lastTime > 120 ? 0 : drag.velocity
  layout = { ...layout, sheet: snapSheet(height, drag.heights, velocity) }
}

function onHandleCancel(event: PointerEvent) {
  if (!sheetDrag || event.pointerId !== sheetDrag.pointerId) return
  cancelSheetDrag()
}

function cancelSheetDrag() {
  if (!sheetDrag) return
  layout = sheetDrag.before
  sheetDrag = null
  dragHeight = null
}

function releaseCapture(event: PointerEvent) {
  const target = event.currentTarget as HTMLElement
  if (target.hasPointerCapture(event.pointerId)) target.releasePointerCapture(event.pointerId)
}

function otherPanel(id: PanelId): PanelId {
  return id === 'display' ? 'inspector' : 'display'
}

function widthBounds(id: PanelId) {
  return panelWidthBounds(id, widths[otherPanel(id)], viewportWidth)
}

/** Display grows rightwards, the inspector leftwards. */
function growth(id: PanelId, dx: number): number {
  return id === 'display' ? dx : -dx
}

function onResizeDown(event: PointerEvent, id: PanelId) {
  if (widthDrag || !event.isPrimary || event.button !== 0) return
  event.preventDefault()
  widthDrag = {
    id,
    pointerId: event.pointerId,
    startX: event.clientX,
    startWidth: widths[id],
    before: layout,
  }
  ;(event.currentTarget as HTMLElement).setPointerCapture(event.pointerId)
}

function onResizeMove(event: PointerEvent) {
  const drag = widthDrag
  if (!drag || event.pointerId !== drag.pointerId) return
  const width = drag.startWidth + growth(drag.id, event.clientX - drag.startX)
  layout = resizePanel(layout, drag.id, width, viewportWidth)
}

function onResizeUp(event: PointerEvent) {
  if (!widthDrag || event.pointerId !== widthDrag.pointerId) return
  widthDrag = null
  releaseCapture(event)
  saveDesktopPanels(layout)
}

function onResizeCancel(event: PointerEvent) {
  if (!widthDrag || event.pointerId !== widthDrag.pointerId) return
  layout = widthDrag.before
  widthDrag = null
}

function onResizeKey(event: KeyboardEvent, id: PanelId) {
  const { min, max } = widthBounds(id)
  let width: number
  switch (event.key) {
    case 'ArrowLeft':
      width = widths[id] + growth(id, -RESIZE_STEP)
      break
    case 'ArrowRight':
      width = widths[id] + growth(id, RESIZE_STEP)
      break
    case 'Home':
      width = min
      break
    case 'End':
      width = max
      break
    default:
      return
  }
  event.preventDefault()
  layout = resizePanel(layout, id, width, viewportWidth)
  saveDesktopPanels(layout)
}
</script>

{#if mode !== 'wide'}
  <div
    bind:this={sheetBar}
    class="sheet-bar"
    class:open={sheetOpen}
    class:dragging={dragHeight !== null}
    data-mode={mode}
    data-sheet={layout.sheet}
    style:--sheet-h={dragHeight === null ? undefined : `${dragHeight}px`}
  >
    {#if mode === 'portrait'}
      <!-- Pointer-only drag handle; the size, tab and close buttons are the keyboard equivalent. -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="handle"
        aria-hidden="true"
        onpointerdown={onHandleDown}
        onpointermove={onHandleMove}
        onpointerup={onHandleUp}
        onpointercancel={onHandleCancel}
        onlostpointercapture={onHandleCancel}
      ></div>
    {/if}
    <div class="bar-row">
      <div class="tabs" role="group" aria-label={zh.panels.label}>
        {#each PANELS as panel (panel.id)}
          <button
            type="button"
            bind:this={tabs[panel.id]}
            class:active={visible(panel.id)}
            aria-expanded={visible(panel.id)}
            aria-controls={`map-panel-${panel.id}`}
            onclick={() => toggle(panel.id)}>{panel.label}</button
          >
        {/each}
      </div>
      {#if sheetOpen}
        {#if mode === 'portrait'}
          <button type="button" class="size" onclick={() => (layout = toggleSheetSize(layout))}>
            {layout.sheet === 'full' ? zh.panels.collapse : zh.panels.expand}
          </button>
        {/if}
        <button
          type="button"
          class="close"
          aria-label={zh.panels.close}
          title={zh.panels.close}
          onclick={() => (layout = closeSheet(layout))}
        >
          <span aria-hidden="true">×</span>
        </button>
      {/if}
    </div>
  </div>
{/if}

{#each PANELS as panel (panel.id)}
  <section
    bind:this={panels[panel.id]}
    class="panel {panel.id}"
    class:collapsed={mode === 'wide' && !visible(panel.id)}
    class:dragging={dragHeight !== null}
    data-mode={mode}
    data-sheet={layout.sheet}
    hidden={mode !== 'wide' && !visible(panel.id)}
    style:width={mode === 'wide' && visible(panel.id) ? `${widths[panel.id]}px` : undefined}
    style:--sheet-h={dragHeight === null ? undefined : `${dragHeight}px`}
  >
    {#if mode === 'wide'}
      <button
        type="button"
        class="panel-head"
        bind:this={heads[panel.id]}
        aria-expanded={visible(panel.id)}
        aria-controls={`map-panel-${panel.id}`}
        onclick={() => toggle(panel.id)}
      >
        <span>{panel.label}</span>
        <span class="chevron" aria-hidden="true">{visible(panel.id) ? '▾' : '▸'}</span>
      </button>
      {#if visible(panel.id)}
        {@const bounds = widthBounds(panel.id)}
        <!-- Window-splitter pattern: focusable separator, arrow keys / Home / End resize. -->
        <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
        <div
          class="resizer"
          role="separator"
          tabindex="0"
          aria-orientation="vertical"
          aria-label={panel.resizeLabel}
          aria-controls={`map-panel-${panel.id}`}
          aria-valuenow={widths[panel.id]}
          aria-valuemin={bounds.min}
          aria-valuemax={bounds.max}
          title={panel.resizeLabel}
          onpointerdown={(event) => onResizeDown(event, panel.id)}
          onpointermove={onResizeMove}
          onpointerup={onResizeUp}
          onpointercancel={onResizeCancel}
          onlostpointercapture={onResizeCancel}
          onkeydown={(event) => onResizeKey(event, panel.id)}
        ></div>
      {/if}
    {/if}
    <!-- Kept mounted while hidden so search text, expanded groups, tabs and scroll survive. -->
    <div class="panel-body" id={`map-panel-${panel.id}`} hidden={!visible(panel.id)}>
      {@render (panel.id === 'display' ? display : inspector)()}
    </div>
  </section>
{/each}

<div
  class="rail-dock"
  bind:this={railDock}
  class:dragging={dragHeight !== null}
  data-mode={mode}
  data-sheet={layout.sheet}
  style:right={railRight}
  style:--sheet-h={dragHeight === null ? undefined : `${dragHeight}px`}
>
  {@render rail()}
</div>

<style>
  /* Opaque graphite tools docked flush to the window edges; hairlines, no glass. */
  .panel,
  .sheet-bar {
    --bar-h: 52px;
    --side-w: min(340px, 45vw);
    position: absolute;
    z-index: 5;
    border: 0 solid var(--border);
    background: var(--surface);
    pointer-events: auto;
  }

  /* Portrait bar = 24 px handle + 52 px tab row. */
  [data-mode='portrait'] {
    --bar-h: 76px;
  }

  /* Content heights; bar + content stays within 60dvh. Mirrors sheetHeights() in panel-layout.ts. */
  [data-sheet='closed'] {
    --sheet-h: 0px;
  }

  [data-sheet='compact'] {
    --sheet-h: min(40dvh, 22rem, calc(60dvh - var(--bar-h)));
  }

  [data-sheet='full'] {
    --sheet-h: calc(60dvh - var(--bar-h));
  }

  .panel {
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow: hidden;
  }

  .panel[hidden],
  .panel-body[hidden] {
    display: none;
  }

  .panel-body {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    min-height: 0;
  }

  /* Wide: two independent side tools docked under the band. Open ones run down to the status bar;
     collapsed ones shrink to their header tab. Open widths come from the inline style. Visible
     overflow lets the width handle sit just outside the panel, clear of its scrollbar; the scroll
     containers inside still clip their own content. */
  .panel[data-mode='wide'] {
    top: var(--top);
    max-height: calc(100dvh - var(--top) - var(--status-h));
    overflow: visible;
    box-shadow: 0 10px 28px rgb(0 0 0 / 35%);
  }

  .panel[data-mode='wide']:not(.collapsed) {
    bottom: var(--status-h);
  }

  .panel.display[data-mode='wide'] {
    left: 0;
    border-right-width: 1px;
  }

  .panel.inspector[data-mode='wide'] {
    right: 0;
    border-left-width: 1px;
  }

  .panel.collapsed {
    border-bottom-width: 1px;
  }

  .panel.display.collapsed {
    border-bottom-right-radius: 4px;
  }

  .panel.inspector.collapsed {
    border-bottom-left-radius: 4px;
  }

  /* Compact flat header: tracked label, hairline below. */
  .panel-head {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 1.2rem;
    min-height: 36px;
    padding: 0 0.85rem;
    border: 0;
    color: var(--muted);
    background: var(--bg);
    font-size: 0.74rem;
    font-weight: 600;
    letter-spacing: 0.18em;
    text-align: left;
    cursor: pointer;
  }

  .panel-head:hover {
    color: var(--text);
  }

  .panel:not(.collapsed) > .panel-head {
    border-bottom: 1px solid var(--border);
    color: var(--text);
  }

  .chevron {
    color: var(--muted);
    font-size: 0.65rem;
    letter-spacing: 0;
  }

  .panel-head:hover .chevron {
    color: var(--accent);
  }

  .resizer {
    position: absolute;
    top: 0;
    bottom: 0;
    z-index: 1;
    width: 10px;
    cursor: col-resize;
    touch-action: none;
  }

  .display > .resizer {
    right: -11px;
  }

  .inspector > .resizer {
    left: -11px;
  }

  .resizer::after {
    position: absolute;
    top: 50%;
    left: 4px;
    width: 2px;
    height: 2.5rem;
    border-radius: 1px;
    background: var(--border);
    content: '';
    transform: translateY(-50%);
  }

  .resizer:hover::after,
  .resizer:focus-visible::after {
    background: var(--accent);
  }

  .resizer:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }

  /* Narrow: one drawer with a tab bar. */
  .sheet-bar {
    display: flex;
    flex-direction: column;
    height: var(--bar-h);
    background: var(--bg);
  }

  .handle {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    height: 24px;
    cursor: grab;
    touch-action: none;
  }

  .handle::before {
    width: 36px;
    height: 3px;
    border-radius: 2px;
    background: var(--border);
    content: '';
  }

  .handle:hover::before,
  .sheet-bar.dragging .handle::before {
    background: var(--muted);
  }

  .sheet-bar.dragging .handle {
    cursor: grabbing;
  }

  .bar-row {
    display: flex;
    flex: 1;
    align-items: stretch;
    gap: 0;
    padding: 0 4px;
  }

  .tabs {
    display: flex;
    flex: 1;
  }

  .sheet-bar button {
    min-width: 44px;
    min-height: 44px;
    padding: 0 0.9rem;
    border: 0;
    border-radius: 0;
    color: var(--muted);
    background: transparent;
    font-size: 0.86rem;
    letter-spacing: 0.08em;
    cursor: pointer;
  }

  .tabs button {
    flex: 1;
  }

  .sheet-bar button:hover {
    color: var(--text);
  }

  /* Selected tab: restrained ochre text and underline, no filled pill. */
  .tabs button.active {
    color: var(--accent);
    box-shadow: inset 0 -2px 0 var(--accent);
  }

  .sheet-bar .size {
    align-self: center;
    min-height: 32px;
    margin: 0 4px;
    padding: 0 0.7rem;
    border: 1px solid var(--border);
    border-radius: 4px;
    color: var(--text);
  }

  .sheet-bar .close {
    font-size: 1.2rem;
    letter-spacing: 0;
  }

  .sheet-bar[data-mode='portrait'] {
    right: 0;
    bottom: calc(var(--status-h) + var(--sheet-h));
    left: 0;
    border-top-width: 1px;
    transition: bottom 0.18s ease-out;
  }

  .sheet-bar[data-mode='portrait'].open .bar-row {
    border-bottom: 1px solid var(--border);
  }

  .panel[data-mode='portrait'] {
    right: 0;
    bottom: var(--status-h);
    left: 0;
    height: var(--sheet-h);
    transition: height 0.18s ease-out;
  }

  .sheet-bar.dragging,
  .panel.dragging,
  .rail-dock.dragging {
    transition: none;
  }

  /* Landscape: one tool docked flush right, between band and status bar. */
  .sheet-bar[data-mode='landscape'] {
    top: var(--top);
    right: 0;
    width: var(--side-w);
    border-width: 0 0 1px 1px;
    border-bottom-left-radius: 4px;
  }

  .sheet-bar[data-mode='landscape'].open {
    border-bottom-left-radius: 0;
  }

  .panel[data-mode='landscape'] {
    top: calc(var(--top) + var(--bar-h));
    right: 0;
    bottom: var(--status-h);
    width: var(--side-w);
    border-left-width: 1px;
  }

  /* Navigation rail: wide → bottom-right, left of an open inspector; portrait → horizontal, riding
     above the drawer; landscape → bottom-left, away from the right-hand panel. */
  .rail-dock {
    position: absolute;
    z-index: 4;
    pointer-events: auto;
  }

  .rail-dock[data-mode='wide'] {
    right: 12px;
    bottom: calc(var(--status-h) + 12px);
  }

  .rail-dock[data-mode='portrait'] {
    --bar-h: 76px;
    right: 8px;
    bottom: calc(var(--status-h) + var(--bar-h) + var(--sheet-h) + 8px);
    transition: bottom 0.18s ease-out;
  }

  .rail-dock[data-mode='landscape'] {
    bottom: calc(var(--status-h) + 12px);
    left: 12px;
  }

  button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }

  @media (prefers-reduced-motion: reduce) {
    .sheet-bar,
    .panel,
    .rail-dock {
      transition: none !important;
    }
  }
</style>
