import { afterEach, describe, expect, it, vi } from 'vitest'
import {
  closeSheet,
  fitPanelWidths,
  initialPanelLayout,
  layoutMode,
  MIN_MAP_GAP,
  modeFromMatches,
  openPanel,
  PANEL_WIDTHS,
  type PanelLayout,
  panelVisible,
  panelWidthBounds,
  resizePanel,
  saveDesktopPanels,
  sheetHeights,
  showSelection,
  snapSheet,
  tapSheetHandle,
  togglePanel,
  toggleSheetSize,
} from '../src/lib/panel-layout'

const STORAGE_KEY = 'cu-world-map:panel-layout:v1'

function stubStorage(raw: string | null) {
  const setItem = vi.fn<Storage['setItem']>()
  vi.stubGlobal('localStorage', { getItem: vi.fn(() => raw), setItem })
  return setItem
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

describe('layout mode', () => {
  it.each([
    [1440, 900, 'wide'],
    [1280, 720, 'wide'],
    [960, 1280, 'wide'],
    [959, 600, 'landscape'],
    [800, 600, 'landscape'],
    [844, 390, 'landscape'],
    [667, 375, 'landscape'],
    [800, 1280, 'portrait'],
    [390, 844, 'portrait'],
    [600, 600, 'portrait'],
  ] as const)('%i × %i is %s', (width, height, expected) => {
    expect(layoutMode(width, height)).toBe(expected)
  })

  it('maps media query matches the same way', () => {
    expect(modeFromMatches(true, false)).toBe('wide')
    expect(modeFromMatches(true, true)).toBe('wide')
    expect(modeFromMatches(false, true)).toBe('landscape')
    expect(modeFromMatches(false, false)).toBe('portrait')
  })
})

describe('initial layout', () => {
  it('opens the display panel and closes the inspector and drawer by default', () => {
    stubStorage(null)
    expect(initialPanelLayout()).toEqual(layout())
  })

  it('restores the remembered desktop panels but never a narrow drawer', () => {
    stubStorage(
      JSON.stringify({
        version: 1,
        displayOpen: false,
        inspectorOpen: true,
        displayWidth: 360,
        inspectorWidth: 420,
      }),
    )
    expect(initialPanelLayout()).toEqual(
      layout({
        displayOpen: false,
        inspectorOpen: true,
        displayWidth: 360,
        inspectorWidth: 420,
        sheet: 'closed',
      }),
    )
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
    ['another version', JSON.stringify({ version: 2, displayOpen: false })],
    ['non-boolean fields', JSON.stringify({ version: 1, displayOpen: 'no', inspectorOpen: 1 })],
    [
      'non-numeric widths',
      JSON.stringify({ version: 1, displayWidth: 'wide', inspectorWidth: null }),
    ],
  ])('falls back to defaults for %s', (_, raw) => {
    stubStorage(raw)
    expect(initialPanelLayout()).toEqual(layout())
  })

  it('falls back to defaults when storage throws', () => {
    vi.stubGlobal('localStorage', {
      getItem: () => {
        throw new Error('blocked')
      },
    })
    expect(initialPanelLayout()).toEqual(layout())
  })

  it('persists only the desktop panel state', () => {
    const setItem = stubStorage(null)
    saveDesktopPanels(
      layout({ displayOpen: false, inspectorOpen: true, displayWidth: 320, sheet: 'full' }),
    )
    expect(setItem).toHaveBeenCalledExactlyOnceWith(STORAGE_KEY, expect.any(String))
    expect(JSON.parse(setItem.mock.calls[0][1])).toEqual({
      version: 1,
      displayOpen: false,
      inspectorOpen: true,
      displayWidth: 320,
      inspectorWidth: 340,
    })
  })

  it('keeps working when persistence throws', () => {
    vi.stubGlobal('localStorage', {
      setItem: () => {
        throw new Error('quota')
      },
    })
    expect(() => saveDesktopPanels(layout())).not.toThrow()
  })
})

describe('wide mode', () => {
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

  it('opens (never closes) the inspector from the layer title or warning badge', () => {
    const opened = openPanel(layout(), 'wide', 'inspector')
    expect(opened).toEqual(layout({ inspectorOpen: true }))
    expect(openPanel(opened, 'wide', 'inspector')).toEqual(opened)
  })
})

describe('desktop panel widths', () => {
  it('keeps the preferred widths when they fit beside the clear map gap', () => {
    expect(fitPanelWidths(layout(), 1440)).toEqual({ display: 300, inspector: 340 })
    expect(fitPanelWidths(layout(), 960)).toEqual({ display: 300, inspector: 340 })
  })

  it('shrinks wide preferences on a narrower desktop without forgetting them', () => {
    const wide = layout({ displayWidth: 480, inspectorWidth: 560 })
    const fitted = fitPanelWidths(wide, 960)
    expect(fitted.display + fitted.inspector).toBeLessThanOrEqual(960 - 36 - MIN_MAP_GAP)
    expect(fitted.display).toBeGreaterThanOrEqual(PANEL_WIDTHS.display.min)
    expect(fitted.inspector).toBeGreaterThanOrEqual(PANEL_WIDTHS.inspector.min)
    expect(fitPanelWidths(wide, 1920)).toEqual({ display: 480, inspector: 560 })
  })

  it('bounds a resize by the panel limits and the other panel', () => {
    expect(panelWidthBounds('display', 340, 1920)).toEqual({ min: 240, max: 480 })
    expect(panelWidthBounds('display', 340, 960)).toEqual({ min: 240, max: 960 - 36 - 240 - 340 })
    expect(resizePanel(layout(), 'display', 9999, 960).displayWidth).toBe(344)
    expect(resizePanel(layout(), 'display', 10, 960).displayWidth).toBe(240)
    expect(resizePanel(layout(), 'inspector', 400.4, 1440).inspectorWidth).toBe(400)
  })

  it('returns the same object when a resize does not change anything', () => {
    const state = layout()
    expect(resizePanel(state, 'display', 300, 1440)).toBe(state)
  })
})

describe('portrait drawer', () => {
  it('shows nothing until a tab is chosen, then opens it at full size', () => {
    let state = layout()
    expect(panelVisible(state, 'portrait', 'display')).toBe(false)
    state = togglePanel(state, 'portrait', 'display')
    expect(state.sheet).toBe('full')
    expect(panelVisible(state, 'portrait', 'display')).toBe(true)
    expect(panelVisible(state, 'portrait', 'inspector')).toBe(false)
  })

  it('switches tabs, and the visible tab closes the drawer', () => {
    let state = togglePanel(layout(), 'portrait', 'display')
    state = togglePanel(state, 'portrait', 'inspector')
    expect(state).toMatchObject({ tab: 'inspector', sheet: 'full' })
    state = togglePanel(state, 'portrait', 'inspector')
    expect(state.sheet).toBe('closed')
  })

  it('opens a selection in the compact drawer', () => {
    const state = showSelection(layout(), 'portrait')
    expect(state).toMatchObject({ tab: 'inspector', sheet: 'compact' })
    expect(panelVisible(state, 'portrait', 'inspector')).toBe(true)
  })

  it('keeps an expanded drawer expanded for a selection', () => {
    const state = showSelection(layout({ sheet: 'full', tab: 'display' }), 'portrait')
    expect(state).toMatchObject({ tab: 'inspector', sheet: 'full' })
  })

  it('does not shrink a compact drawer that is already open', () => {
    const state = showSelection(layout({ sheet: 'compact', tab: 'inspector' }), 'portrait')
    expect(state.sheet).toBe('compact')
  })

  it('expands and collapses with the handle and closes explicitly', () => {
    let state = showSelection(layout(), 'portrait')
    state = toggleSheetSize(state)
    expect(state.sheet).toBe('full')
    state = toggleSheetSize(state)
    expect(state.sheet).toBe('compact')
    state = closeSheet(state)
    expect(state.sheet).toBe('closed')
    expect(toggleSheetSize(state).sheet).toBe('closed')
  })

  it('opens the inspector fully from the layer title', () => {
    expect(openPanel(layout({ sheet: 'compact' }), 'portrait', 'inspector')).toMatchObject({
      tab: 'inspector',
      sheet: 'full',
    })
  })

  it('steps through the stops when the handle is tapped', () => {
    let state = tapSheetHandle(layout())
    expect(state.sheet).toBe('compact')
    state = tapSheetHandle(state)
    expect(state.sheet).toBe('full')
    expect(tapSheetHandle(state).sheet).toBe('compact')
  })

  it('never changes the remembered desktop panels', () => {
    let state = layout()
    state = togglePanel(state, 'portrait', 'inspector')
    state = showSelection(state, 'portrait')
    state = closeSheet(state)
    expect(state).toMatchObject({ displayOpen: true, inspectorOpen: false })
  })
})

describe('portrait drawer drag', () => {
  const BAR = 76

  it('keeps the bar plus content within 60% of the viewport', () => {
    for (const viewport of [844, 1280, 568, 400]) {
      const { compact, full } = sheetHeights(viewport, BAR)
      expect(full + BAR).toBeLessThanOrEqual(viewport * 0.6 + 1e-9)
      expect(compact).toBeLessThanOrEqual(full)
    }
    const phone = sheetHeights(844, BAR)
    expect(phone.compact).toBeCloseTo(337.6)
    expect(phone.full).toBeCloseTo(430.4)
    expect(sheetHeights(1280, BAR).compact).toBe(352)
  })

  it('never reports negative heights on a tiny viewport', () => {
    expect(sheetHeights(100, BAR)).toEqual({ compact: 0, full: 0 })
  })

  const heights = { compact: 300, full: 430 }

  it.each([
    [0, 'closed'],
    [140, 'closed'],
    [160, 'compact'],
    [360, 'compact'],
    [370, 'full'],
    [430, 'full'],
  ] as const)('a slow release at %ipx settles on %s', (height, expected) => {
    expect(snapSheet(height, heights, 0)).toBe(expected)
  })

  it('moves a flick to the next stop in its direction', () => {
    expect(snapSheet(40, heights, 0.8)).toBe('compact')
    expect(snapSheet(310, heights, 0.8)).toBe('full')
    expect(snapSheet(430, heights, 0.8)).toBe('full')
    expect(snapSheet(400, heights, -0.8)).toBe('compact')
    expect(snapSheet(290, heights, -0.8)).toBe('closed')
    expect(snapSheet(0, heights, -0.8)).toBe('closed')
  })

  it('ignores speeds below the flick threshold', () => {
    expect(snapSheet(310, heights, 0.3)).toBe('compact')
  })
})

describe('landscape side panel', () => {
  it('opens a selection in the full side panel', () => {
    expect(showSelection(layout(), 'landscape')).toMatchObject({
      tab: 'inspector',
      sheet: 'full',
    })
  })

  it('treats a compact drawer carried over from portrait as open', () => {
    const state = layout({ tab: 'inspector', sheet: 'compact' })
    expect(panelVisible(state, 'landscape', 'inspector')).toBe(true)
  })
})

describe('mode changes', () => {
  it('keep both the desktop and the narrow state, so rotating back restores each', () => {
    const narrow = showSelection(layout(), 'portrait')
    expect(panelVisible(narrow, 'wide', 'display')).toBe(true)
    expect(panelVisible(narrow, 'wide', 'inspector')).toBe(false)
    expect(panelVisible(narrow, 'portrait', 'inspector')).toBe(true)
    expect(panelVisible(narrow, 'landscape', 'inspector')).toBe(true)
  })
})
