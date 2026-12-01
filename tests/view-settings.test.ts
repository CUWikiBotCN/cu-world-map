import { readFileSync } from 'node:fs'
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { ViewSettings } from '../src/lib/generated/ViewSettings'
import {
  bindViewSettingsApplier,
  loadViewSettings,
  updateViewSettings,
} from '../src/lib/stores/view-settings.svelte'

const STORAGE_KEY = 'cu-world-map:view-settings:v1'
const SHARED_DEFAULTS = JSON.parse(
  readFileSync(new URL('../fixtures/view-settings.default.json', import.meta.url), 'utf8'),
) as ViewSettings

function stubStorage(payload: unknown) {
  const getItem = vi.fn((key: string) =>
    key === STORAGE_KEY && payload !== undefined ? JSON.stringify(payload) : null,
  )
  const setItem = vi.fn()
  vi.stubGlobal('localStorage', { getItem, setItem })
  return { getItem, setItem }
}

afterEach(() => {
  bindViewSettingsApplier(null)
  vi.unstubAllGlobals()
})

describe('view settings store', () => {
  it('reads the documented key and fills missing fields from the defaults', () => {
    const { getItem } = stubStorage({ version: 1, settings: { terrain: false } })
    const settings = loadViewSettings()
    expect(getItem).toHaveBeenCalledWith(STORAGE_KEY)
    expect(settings.terrain).toBe(false)
    expect(settings.objectSource).toBe('all')
    expect(settings.hostSyncedOverlay).toBe(false)
    expect(settings.post.bloomIntensity).toBe(1)
    expect(settings.groups).toEqual({})
  })

  it('keeps valid overrides and clamps numeric fields', () => {
    stubStorage({
      version: 1,
      settings: {
        lighting: 'unlit',
        ambientBoost: 5,
        lightIntensity: -2,
        objectSource: 'hostSynced',
        hostSyncedOverlay: true,
        groups: { terrain: false, broken: 'yes' },
        post: { posterizeSteps: 9000, brightness: 3 },
      },
    })
    const settings = loadViewSettings()
    expect(settings.lighting).toBe('unlit')
    expect(settings.ambientBoost).toBe(1)
    expect(settings.lightIntensity).toBe(0)
    expect(settings.objectSource).toBe('hostSynced')
    expect(settings.hostSyncedOverlay).toBe(true)
    expect(settings.groups).toEqual({ terrain: false })
    expect(settings.post.posterizeSteps).toBe(1024)
    expect(settings.post.brightness).toBe(1)
  })

  it('rejects unknown enum values instead of forwarding them to the renderer', () => {
    stubStorage({ version: 1, settings: { lighting: 'bright', minification: 'sharp' } })
    const settings = loadViewSettings()
    expect(settings.lighting).toBe('game')
    expect(settings.minification).toBe('smooth')
  })

  it('ignores settings written by another storage version', () => {
    stubStorage({ version: 2, settings: { terrain: false } })
    expect(loadViewSettings().terrain).toBe(true)
  })

  it('defaults to anonymous player names without storage', () => {
    vi.stubGlobal('localStorage', undefined)
    expect(loadViewSettings().showPlayerNames).toBe(false)
  })

  it('returns an independent default object per load', () => {
    stubStorage(undefined)
    const first = loadViewSettings()
    const second = loadViewSettings()
    first.groups.terrain = false
    expect(second.groups).toEqual({})
  })

  it('matches the shared Rust defaults fixture', () => {
    stubStorage(undefined)
    expect(loadViewSettings()).toEqual(SHARED_DEFAULTS)
  })

  it('keeps valid background colors and rejects invalid ones', () => {
    stubStorage({ version: 1, settings: { background: { color: [10, 20, 30] } } })
    expect(loadViewSettings().background.color).toEqual([10, 20, 30])
    stubStorage({ version: 1, settings: { background: { color: [300, -1, 0] } } })
    expect(loadViewSettings().background.color).toBeNull()
    stubStorage({ version: 1, settings: { background: { color: 'red' } } })
    expect(loadViewSettings().background.color).toBeNull()
  })

  it('defaults to anonymous names when reading storage throws', () => {
    vi.stubGlobal('localStorage', {
      getItem: () => {
        throw new Error('blocked')
      },
      setItem: vi.fn(),
    })
    expect(loadViewSettings().showPlayerNames).toBe(false)
  })

  it('keeps named players for a corrupt payload', () => {
    vi.stubGlobal('localStorage', { getItem: () => '{', setItem: vi.fn() })
    const settings = loadViewSettings()
    expect(settings.terrain).toBe(true)
    expect(settings.showPlayerNames).toBe(true)
  })

  it('applies once even when persistence throws', () => {
    vi.stubGlobal('localStorage', {
      getItem: () => null,
      setItem: () => {
        throw new Error('quota')
      },
    })
    const applied: ViewSettings[] = []
    bindViewSettingsApplier((settings) => applied.push(settings))
    expect(() =>
      updateViewSettings((settings) => {
        settings.terrain = false
      }),
    ).not.toThrow()
    expect(applied).toHaveLength(1)
    expect(applied[0].terrain).toBe(false)
    bindViewSettingsApplier(null)
    updateViewSettings((settings) => {
      settings.terrain = true
    })
  })

  it('round-trips the persisted payload through load', () => {
    let stored: string | null = null
    vi.stubGlobal('localStorage', {
      getItem: vi.fn(() => stored),
      setItem: vi.fn((_key: string, value: string) => {
        stored = value
      }),
    })
    updateViewSettings((settings) => {
      settings.terrain = false
      settings.groups = { terrain: false }
    })
    const reloaded = loadViewSettings()
    expect(reloaded.terrain).toBe(false)
    expect(reloaded.groups).toEqual({ terrain: false })
    updateViewSettings((settings) => {
      settings.terrain = true
      settings.groups = {}
    })
  })

  it('applies the new settings once and persists the documented payload', () => {
    const { setItem } = stubStorage(undefined)
    const applied: ViewSettings[] = []
    bindViewSettingsApplier((settings) => applied.push(settings))
    updateViewSettings((settings) => {
      settings.terrain = false
    })
    expect(applied).toHaveLength(1)
    expect(applied[0].terrain).toBe(false)
    const payload = JSON.parse(setItem.mock.calls[0][1] as string)
    expect(payload).toMatchObject({ version: 1, presetKey: null })
    expect(payload.settings.terrain).toBe(false)
    expect(payload.settings.objectSource).toBe('all')
    bindViewSettingsApplier(null)
    updateViewSettings((settings) => {
      settings.terrain = true
    })
    expect(applied).toHaveLength(1)
  })
})
