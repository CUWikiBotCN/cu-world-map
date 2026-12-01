/** Width (CSS px) from which the display panel and inspector float side by side. */
export const WIDE_MIN_WIDTH = 960

const STORAGE_KEY = 'cu-world-map:panel-layout:v1'
const STORAGE_VERSION = 1

/** `wide`: two floating panels; `portrait`: one bottom drawer; `landscape`: one right panel. */
export type LayoutMode = 'wide' | 'portrait' | 'landscape'
export type PanelId = 'display' | 'inspector'
/** Narrow-screen drawer size. Landscape treats any value other than `closed` as open. */
export type SheetSize = 'closed' | 'compact' | 'full'
export type InspectorTab = 'layer' | 'selection' | 'data' | 'online'

export type PanelLayout = {
  /** Wide mode only; remembered in `localStorage`. */
  displayOpen: boolean
  /** Wide mode only; remembered in `localStorage`. */
  inspectorOpen: boolean
  /** Wide mode only; preferred width in CSS px, remembered. Rendered through `fitPanelWidths`. */
  displayWidth: number
  /** Wide mode only; preferred width in CSS px, remembered. Rendered through `fitPanelWidths`. */
  inspectorWidth: number
  /** Narrow modes: which panel the single drawer shows. */
  tab: PanelId
  /** Narrow modes: drawer size. Never persisted, so phones always start with the map clear. */
  sheet: SheetSize
}

type DesktopPanels = Pick<
  PanelLayout,
  'displayOpen' | 'inspectorOpen' | 'displayWidth' | 'inspectorWidth'
>

export const PANEL_WIDTHS: Record<PanelId, { min: number; max: number; initial: number }> = {
  display: { min: 240, max: 480, initial: 300 },
  inspector: { min: 280, max: 560, initial: 340 },
}
/** Map width kept clear between the two desktop panels, so the centre stays reachable. */
export const MIN_MAP_GAP = 240
/** 12 px outer margins on both sides plus 12 px around the clear gap. */
const PANEL_MARGINS = 36

/** Portrait drawer: the compact stop is capped at 22rem (352 px at the default font size). */
export const SHEET_COMPACT_MAX = 352
/** Fraction of the viewport the drawer may use, tab bar and handle included. */
export const SHEET_FULL_FRACTION = 0.6
export const SHEET_COMPACT_FRACTION = 0.4
/** Release speed (px/ms) that moves the drawer to the next stop regardless of position. */
const FLICK_SPEED = 0.5

export function layoutMode(width: number, height: number): LayoutMode {
  return modeFromMatches(width >= WIDE_MIN_WIDTH, width > height)
}

/** Same rule as `layoutMode`, fed by `(min-width)` and `(orientation: landscape)` media queries. */
export function modeFromMatches(wide: boolean, landscape: boolean): LayoutMode {
  if (wide) return 'wide'
  return landscape ? 'landscape' : 'portrait'
}

function layoutQueries() {
  return [
    globalThis.matchMedia(`(min-width: ${WIDE_MIN_WIDTH}px)`),
    globalThis.matchMedia('(orientation: landscape)'),
  ] as const
}

export function currentLayoutMode(): LayoutMode {
  if (typeof globalThis.matchMedia !== 'function') return 'wide'
  const [wide, landscape] = layoutQueries()
  return modeFromMatches(wide.matches, landscape.matches)
}

/** Calls `onChange` whenever the breakpoint or orientation flips; returns the unsubscribe. */
export function watchLayoutMode(onChange: (mode: LayoutMode) => void): () => void {
  if (typeof globalThis.matchMedia !== 'function') return () => {}
  const queries = layoutQueries()
  const update = () => onChange(modeFromMatches(queries[0].matches, queries[1].matches))
  for (const query of queries) query.addEventListener('change', update)
  return () => {
    for (const query of queries) query.removeEventListener('change', update)
  }
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value))
}

function storedWidth(value: unknown, id: PanelId): number {
  const spec = PANEL_WIDTHS[id]
  if (typeof value !== 'number' || !Number.isFinite(value)) return spec.initial
  return Math.round(clamp(value, spec.min, spec.max))
}

function loadDesktopPanels(): DesktopPanels {
  const defaults: DesktopPanels = {
    displayOpen: true,
    inspectorOpen: false,
    displayWidth: PANEL_WIDTHS.display.initial,
    inspectorWidth: PANEL_WIDTHS.inspector.initial,
  }
  try {
    const raw = globalThis.localStorage?.getItem(STORAGE_KEY)
    if (!raw) return defaults
    const parsed: unknown = JSON.parse(raw)
    if (parsed === null || typeof parsed !== 'object') return defaults
    const value = parsed as Record<string, unknown>
    if (value.version !== STORAGE_VERSION) return defaults
    return {
      displayOpen:
        typeof value.displayOpen === 'boolean' ? value.displayOpen : defaults.displayOpen,
      inspectorOpen:
        typeof value.inspectorOpen === 'boolean' ? value.inspectorOpen : defaults.inspectorOpen,
      displayWidth: storedWidth(value.displayWidth, 'display'),
      inspectorWidth: storedWidth(value.inspectorWidth, 'inspector'),
    }
  } catch {
    return defaults
  }
}

/** Persist the desktop panel state. Call only for explicit wide-mode toggles and resizes. */
export function saveDesktopPanels(layout: PanelLayout) {
  try {
    globalThis.localStorage?.setItem(
      STORAGE_KEY,
      JSON.stringify({
        version: STORAGE_VERSION,
        displayOpen: layout.displayOpen,
        inspectorOpen: layout.inspectorOpen,
        displayWidth: layout.displayWidth,
        inspectorWidth: layout.inspectorWidth,
      }),
    )
  } catch {
    // Storage can be unavailable in private windows; the layout still works in memory.
  }
}

export function initialPanelLayout(): PanelLayout {
  return { ...loadDesktopPanels(), tab: 'display', sheet: 'closed' }
}

export function panelVisible(layout: PanelLayout, mode: LayoutMode, id: PanelId): boolean {
  if (mode === 'wide') return id === 'display' ? layout.displayOpen : layout.inspectorOpen
  return layout.sheet !== 'closed' && layout.tab === id
}

/**
 * Wide: flip that panel only. Narrow: the drawer tabs act as toggles — the visible tab closes the
 * drawer, any other tab switches to it at full size.
 */
export function togglePanel(layout: PanelLayout, mode: LayoutMode, id: PanelId): PanelLayout {
  if (mode === 'wide') {
    return id === 'display'
      ? { ...layout, displayOpen: !layout.displayOpen }
      : { ...layout, inspectorOpen: !layout.inspectorOpen }
  }
  if (panelVisible(layout, mode, id)) return { ...layout, sheet: 'closed' }
  return { ...layout, tab: id, sheet: 'full' }
}

/** Open (never close) a panel, e.g. from the layer title or the warning badge. */
export function openPanel(layout: PanelLayout, mode: LayoutMode, id: PanelId): PanelLayout {
  if (mode === 'wide') {
    return id === 'display' ? { ...layout, displayOpen: true } : { ...layout, inspectorOpen: true }
  }
  return { ...layout, tab: id, sheet: 'full' }
}

export function closeSheet(layout: PanelLayout): PanelLayout {
  return { ...layout, sheet: 'closed' }
}

/** Portrait size button: compact ↔ full. A closed drawer stays closed. */
export function toggleSheetSize(layout: PanelLayout): PanelLayout {
  if (layout.sheet === 'closed') return layout
  return { ...layout, sheet: layout.sheet === 'full' ? 'compact' : 'full' }
}

/** A tap (no drag) on the portrait handle: closed → compact → full → compact. */
export function tapSheetHandle(layout: PanelLayout): PanelLayout {
  return layout.sheet === 'closed' ? { ...layout, sheet: 'compact' } : toggleSheetSize(layout)
}

/**
 * A map tap selected something. Portrait opens the inspector in the compact drawer so the tapped
 * spot stays visible, unless the drawer is already fully expanded.
 */
export function showSelection(layout: PanelLayout, mode: LayoutMode): PanelLayout {
  if (mode === 'wide') return { ...layout, inspectorOpen: true }
  if (mode === 'landscape') return { ...layout, tab: 'inspector', sheet: 'full' }
  return { ...layout, tab: 'inspector', sheet: layout.sheet === 'full' ? 'full' : 'compact' }
}

export type SheetHeights = { compact: number; full: number }

/**
 * Content heights (px, excluding the tab bar) of the two open drawer stops. The bar plus content
 * never exceeds 60 % of the viewport. Mirrors the `--sheet-h` rules in `MapPanels.svelte`.
 */
export function sheetHeights(viewportHeight: number, barHeight: number): SheetHeights {
  const full = Math.max(0, viewportHeight * SHEET_FULL_FRACTION - barHeight)
  return {
    compact: Math.min(viewportHeight * SHEET_COMPACT_FRACTION, SHEET_COMPACT_MAX, full),
    full,
  }
}

/**
 * Where a released drag settles. A flick (|velocity| ≥ 0.5 px/ms, positive = upwards) moves to the
 * next stop in that direction; otherwise the nearest stop wins.
 */
export function snapSheet(height: number, heights: SheetHeights, velocity: number): SheetSize {
  const stops: [SheetSize, number][] = [
    ['closed', 0],
    ['compact', heights.compact],
    ['full', heights.full],
  ]
  if (velocity >= FLICK_SPEED) return stops.find(([, at]) => at > height + 1)?.[0] ?? 'full'
  if (velocity <= -FLICK_SPEED) {
    return [...stops].reverse().find(([, at]) => at < height - 1)?.[0] ?? 'closed'
  }
  let best = stops[0]
  for (const stop of stops) {
    if (Math.abs(stop[1] - height) < Math.abs(best[1] - height)) best = stop
  }
  return best[0]
}

function widthOf(layout: Pick<PanelLayout, 'displayWidth' | 'inspectorWidth'>, id: PanelId) {
  return id === 'display' ? layout.displayWidth : layout.inspectorWidth
}

/** Allowed width range for one desktop panel, given the other panel's rendered width. */
export function panelWidthBounds(
  id: PanelId,
  otherWidth: number,
  viewportWidth: number,
): { min: number; max: number } {
  const spec = PANEL_WIDTHS[id]
  const room = Math.floor(viewportWidth - PANEL_MARGINS - MIN_MAP_GAP - otherWidth)
  return { min: spec.min, max: Math.max(spec.min, Math.min(spec.max, room)) }
}

/**
 * Rendered widths: the remembered preferences, shrunk proportionally when both would not fit next
 * to the clear map gap. Preferences are kept, so a wider window restores them. Both panels count
 * even when one is collapsed, so expanding it never covers the map centre.
 */
export function fitPanelWidths(
  layout: Pick<PanelLayout, 'displayWidth' | 'inspectorWidth'>,
  viewportWidth: number,
): Record<PanelId, number> {
  const display = clamp(layout.displayWidth, PANEL_WIDTHS.display.min, PANEL_WIDTHS.display.max)
  const inspector = clamp(
    layout.inspectorWidth,
    PANEL_WIDTHS.inspector.min,
    PANEL_WIDTHS.inspector.max,
  )
  const budget = viewportWidth - PANEL_MARGINS - MIN_MAP_GAP
  if (display + inspector <= budget) return { display, inspector }
  const fittedDisplay = Math.max(
    PANEL_WIDTHS.display.min,
    Math.floor((display * budget) / (display + inspector)),
  )
  const fittedInspector = Math.max(
    PANEL_WIDTHS.inspector.min,
    Math.min(inspector, Math.floor(budget - fittedDisplay)),
  )
  return { display: fittedDisplay, inspector: fittedInspector }
}

/** Set one panel's preferred width, bounded against the other panel's rendered width. */
export function resizePanel(
  layout: PanelLayout,
  id: PanelId,
  width: number,
  viewportWidth: number,
): PanelLayout {
  const other: PanelId = id === 'display' ? 'inspector' : 'display'
  const otherWidth = fitPanelWidths(layout, viewportWidth)[other]
  const { min, max } = panelWidthBounds(id, otherWidth, viewportWidth)
  const next = Math.round(clamp(width, min, max))
  if (next === widthOf(layout, id)) return layout
  return id === 'display' ? { ...layout, displayWidth: next } : { ...layout, inspectorWidth: next }
}
