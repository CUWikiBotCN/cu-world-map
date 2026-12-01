import { afterEach, describe, expect, it, vi } from 'vitest'
import {
  closeSheet,
  currentLayoutMode,
  fitPanelWidths,
  initialPanelLayout,
  MIN_MAP_GAP,
  openPanel,
  PANEL_WIDTHS,
  type PanelLayout,
  panelVisible,
  resizePanel,
  saveDesktopPanels,
  sheetHeights,
  showSelection,
  snapSheet,
  tapSheetHandle,
  togglePanel,
  toggleSheetSize,
  watchLayoutMode,
} from '../src/lib/panel-layout'

const STORAGE_KEY = 'cu-world-map:panel-layout:v1'

function stubStorage(raw?: string) {
  const storage = new Map<string, string>()
  if (raw !== undefined) storage.set(STORAGE_KEY, raw)
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => storage.get(key) ?? null,
    setItem: (key: string, value: string) => storage.set(key, value),
  })
  return storage
}

function layout(overrides: Partial<PanelLayout> = {}): PanelLayout {
  return {
    displayOpen: true,
    inspectorOpen: false,
    displayWidth: 300,
    inspectorWidth: 340,
    tab: 'display',
    sheet: 'closed',
    ...overrides,
  }
}

afterEach(() => {
  vi.unstubAllGlobals()
})

it('tracks rotation and the desktop breakpoint through the viewport media queries', () => {
  const wide = Object.assign(new EventTarget(), { matches: false })
  const landscape = Object.assign(new EventTarget(), { matches: false })
  const queries = new Map([
    ['(min-width: 960px)', wide],
    ['(orientation: landscape)', landscape],
  ])
  vi.stubGlobal('matchMedia', (query: string) => queries.get(query))

  expect(currentLayoutMode()).toBe('portrait')
  const onChange = vi.fn()
  const stopWatching = watchLayoutMode(onChange)
  landscape.matches = true
  landscape.dispatchEvent(new Event('change'))
  expect(onChange).toHaveBeenLastCalledWith('landscape')

  wide.matches = true
  wide.dispatchEvent(new Event('change'))
  expect(onChange).toHaveBeenLastCalledWith('wide')

  stopWatching()
  onChange.mockClear()
  wide.dispatchEvent(new Event('change'))
  landscape.dispatchEvent(new Event('change'))
  expect(onChange).not.toHaveBeenCalled()
})

describe('initial layout', () => {
  it('opens the display panel and closes the inspector and drawer by default', () => {
    stubStorage()
    expect(initialPanelLayout()).toEqual(layout())
  })

  it('restores desktop preferences after reload and starts with the drawer closed', () => {
    const storage = stubStorage()
    const desktop = {
      displayOpen: false,
      inspectorOpen: true,
      displayWidth: 360,
      inspectorWidth: 420,
    }
    saveDesktopPanels(layout({ ...desktop, tab: 'inspector', sheet: 'full' }))

    expect(JSON.parse(storage.get(STORAGE_KEY) ?? '{}')).toEqual({ version: 1, ...desktop })
    expect(initialPanelLayout()).toEqual(layout(desktop))
  })

  it('accepts an older payload without widths', () => {
    stubStorage(JSON.stringify({ version: 1, displayOpen: false, inspectorOpen: true }))
    expect(initialPanelLayout()).toEqual(layout({ displayOpen: false, inspectorOpen: true }))
  })

  it('clamps stored widths to the panel limits', () => {
    stubStorage(JSON.stringify({ version: 1, displayWidth: 10, inspectorWidth: 9000 }))
    expect(initialPanelLayout()).toMatchObject({
      displayWidth: PANEL_WIDTHS.display.min,
      inspectorWidth: PANEL_WIDTHS.inspector.max,
    })
  })

  it.each([
    ['corrupt JSON', '{'],
    ['an unsupported version', JSON.stringify({ version: 2, displayOpen: false })],
  ])('falls back to defaults for %s', (_, raw) => {
    stubStorage(raw)
    expect(initialPanelLayout()).toEqual(layout())
  })

  it('opens and updates desktop panels when local storage is blocked', () => {
    const blocked = () => {
      throw new Error('blocked')
    }
    vi.stubGlobal('localStorage', { getItem: blocked, setItem: blocked })
    const state = initialPanelLayout()
    expect(state).toEqual(layout())
    expect(() => saveDesktopPanels(togglePanel(state, 'wide', 'inspector'))).not.toThrow()
  })
})

describe('desktop panels', () => {
  it('toggles each panel independently', () => {
    let state = layout()
    state = togglePanel(state, 'wide', 'inspector')
    expect(panelVisible(state, 'wide', 'display')).toBe(true)
    expect(panelVisible(state, 'wide', 'inspector')).toBe(true)
    state = togglePanel(state, 'wide', 'display')
    expect(panelVisible(state, 'wide', 'display')).toBe(false)
    expect(panelVisible(state, 'wide', 'inspector')).toBe(true)
  })

  it('opens the inspector for a selection without touching the display panel', () => {
    const state = showSelection(layout({ displayOpen: false }), 'wide')
    expect(state).toEqual(layout({ displayOpen: false, inspectorOpen: true }))
  })

  it('shrinks wide preferences on a narrower desktop without forgetting them', () => {
    const wide = layout({ displayWidth: 480, inspectorWidth: 560 })
    const fitted = fitPanelWidths(wide, 960)
    expect(fitted.display + fitted.inspector).toBeLessThanOrEqual(960 - 36 - MIN_MAP_GAP)
    expect(fitted.display).toBeGreaterThanOrEqual(PANEL_WIDTHS.display.min)
    expect(fitted.inspector).toBeGreaterThanOrEqual(PANEL_WIDTHS.inspector.min)
    expect(fitPanelWidths(wide, 1920)).toEqual({ display: 480, inspector: 560 })
  })

  it('limits a resized panel to its width bounds and the space beside the other panel', () => {
    expect(resizePanel(layout(), 'display', 10, 960).displayWidth).toBe(240)
    expect(resizePanel(layout(), 'display', 9999, 1920).displayWidth).toBe(480)
    expect(resizePanel(layout(), 'display', 9999, 960)).toMatchObject({
      displayWidth: 344,
      inspectorWidth: 340,
    })
    expect(resizePanel(layout(), 'inspector', 410, 1440)).toMatchObject({
      displayWidth: 300,
      inspectorWidth: 410,
    })
  })
})

describe('portrait drawer', () => {
  it('opens one tab at full size, switches tabs, and closes from the active tab', () => {
    const display = togglePanel(layout(), 'portrait', 'display')
    expect(display).toMatchObject({ tab: 'display', sheet: 'full' })
    expect(panelVisible(display, 'portrait', 'display')).toBe(true)

    const inspector = togglePanel(display, 'portrait', 'inspector')
    expect(inspector).toMatchObject({ tab: 'inspector', sheet: 'full' })
    expect(panelVisible(inspector, 'portrait', 'display')).toBe(false)
    expect(panelVisible(inspector, 'portrait', 'inspector')).toBe(true)

    const closed = togglePanel(inspector, 'portrait', 'inspector')
    expect(panelVisible(closed, 'portrait', 'inspector')).toBe(false)
  })

  it('shows a map selection in the compact drawer and preserves an expanded drawer', () => {
    expect(showSelection(layout(), 'portrait')).toMatchObject({
      tab: 'inspector',
      sheet: 'compact',
    })
    const display = togglePanel(layout(), 'portrait', 'display')
    expect(showSelection(display, 'portrait')).toMatchObject({ tab: 'inspector', sheet: 'full' })
  })

  it('expands and collapses with the size button and closes explicitly', () => {
    let state = showSelection(layout(), 'portrait')
    state = toggleSheetSize(state)
    expect(state.sheet).toBe('full')
    state = toggleSheetSize(state)
    expect(state.sheet).toBe('compact')
    state = closeSheet(state)
    expect(state.sheet).toBe('closed')
  })

  it('steps through the stops when the handle is tapped', () => {
    let state = tapSheetHandle(layout())
    expect(state.sheet).toBe('compact')
    state = tapSheetHandle(state)
    expect(state.sheet).toBe('full')
    expect(tapSheetHandle(state).sheet).toBe('compact')
  })
})

describe('portrait drawer drag', () => {
  const BAR = 76

  it('accounts for the bar in the 60% drawer limit and caps the compact stop', () => {
    const phone = sheetHeights(844, BAR)
    expect(phone.compact).toBeCloseTo(337.6)
    expect(phone.full).toBeCloseTo(430.4)
    const short = sheetHeights(300, BAR)
    expect(short.compact).toBe(short.full)
    expect(sheetHeights(1280, BAR).compact).toBe(352)
  })

  it('never reports negative heights on a tiny viewport', () => {
    expect(sheetHeights(100, BAR)).toEqual({ compact: 0, full: 0 })
  })

  const heights = { compact: 300, full: 430 }

  it('slow releases settle on the nearest stop across both midpoints', () => {
    expect(snapSheet(149, heights, 0)).toBe('closed')
    expect(snapSheet(151, heights, 0)).toBe('compact')
    expect(snapSheet(364, heights, 0)).toBe('compact')
    expect(snapSheet(366, heights, 0)).toBe('full')
  })

  it('moves a flick to the next stop in its direction', () => {
    expect(snapSheet(300, heights, 0.49)).toBe('compact')
    expect(snapSheet(0, heights, 0.5)).toBe('compact')
    expect(snapSheet(300, heights, 0.5)).toBe('full')
    expect(snapSheet(430, heights, -0.5)).toBe('compact')
    expect(snapSheet(300, heights, -0.5)).toBe('closed')
    expect(snapSheet(430, heights, 0.8)).toBe('full')
    expect(snapSheet(0, heights, -0.8)).toBe('closed')
  })
})

it('opens a map selection in the full landscape side panel', () => {
  expect(showSelection(layout(), 'landscape')).toMatchObject({
    tab: 'inspector',
    sheet: 'full',
  })
})

it('keeps the compact inspector visible on rotation and preserves desktop panel state', () => {
  let narrow = togglePanel(layout(), 'portrait', 'display')
  narrow = closeSheet(narrow)
  narrow = showSelection(narrow, 'portrait')
  expect(panelVisible(narrow, 'landscape', 'inspector')).toBe(true)
  expect(panelVisible(narrow, 'wide', 'display')).toBe(true)
  expect(panelVisible(narrow, 'wide', 'inspector')).toBe(false)
  expect(panelVisible(narrow, 'portrait', 'inspector')).toBe(true)
})

it('keeps the inspector open when the layer title is pressed again', () => {
  const opened = openPanel(layout(), 'wide', 'inspector')
  expect(panelVisible(opened, 'wide', 'inspector')).toBe(true)
  expect(panelVisible(openPanel(opened, 'wide', 'inspector'), 'wide', 'inspector')).toBe(true)
  expect(openPanel(layout({ sheet: 'compact' }), 'portrait', 'inspector')).toMatchObject({
    tab: 'inspector',
    sheet: 'full',
  })
})
