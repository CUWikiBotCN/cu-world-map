import { readFileSync } from 'node:fs'
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { ViewSettings } from '../src/lib/generated/ViewSettings'
import {
  bindViewSettingsApplier,
  loadViewSettings,
  type PresetKey,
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
  const setItem = vi.fn<Storage['setItem']>()
  vi.stubGlobal('localStorage', { getItem, setItem })
  return { getItem, setItem }
}

async function reloadStore() {
  vi.resetModules()
  return import('../src/lib/stores/view-settings.svelte')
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

  it('round-trips custom settings and their base preset through load', async () => {
    let stored: string | null = null
    const setItem = vi.fn((_key: string, value: string) => {
      stored = value
    })
    vi.stubGlobal('localStorage', { getItem: vi.fn(() => stored), setItem })

    const store = await reloadStore()
    store.applyPreset('dark')
    store.updateViewSettings((settings) => {
      settings.terrain = false
      settings.groups = { terrain: false }
    })
    expect(store.presetState).toEqual({ activePreset: 'dark', custom: true })
    expect(JSON.parse(setItem.mock.calls[1][1])).toMatchObject({
      version: 1,
      presetKey: 'dark',
      custom: true,
      settings: { terrain: false, groups: { terrain: false } },
    })

    const reloaded = await reloadStore()
    const settings = reloaded.loadViewSettings()
    expect(settings).toMatchObject({
      ambientBoost: 0.7,
      terrain: false,
      groups: { terrain: false },
    })
    expect(reloaded.viewSettings).toEqual(settings)
    expect(reloaded.presetState).toEqual({ activePreset: 'dark', custom: true })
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
    const payload = JSON.parse(setItem.mock.calls[0][1])
    expect(payload).toMatchObject({ version: 1, presetKey: null, custom: true })
    expect(payload.settings.terrain).toBe(false)
    expect(payload.settings.objectSource).toBe('all')
    bindViewSettingsApplier(null)
    updateViewSettings((settings) => {
      settings.terrain = true
    })
    expect(applied).toHaveLength(1)
  })

  it('persists liquid settling without calling the runtime settings applier', async () => {
    const { setItem } = stubStorage(undefined)
    const { bindViewSettingsApplier, setLiquidSettle, viewSettings } = await reloadStore()
    const apply = vi.fn()
    bindViewSettingsApplier(apply)

    setLiquidSettle(false)

    expect(viewSettings.liquids.settle).toBe(false)
    expect(apply).not.toHaveBeenCalled()
    expect(setItem).toHaveBeenCalledExactlyOnceWith(STORAGE_KEY, expect.any(String))
    expect(JSON.parse(setItem.mock.calls[0][1])).toMatchObject({
      custom: true,
      settings: { liquids: { settle: false } },
    })
  })

  it.each<{ key: PresetKey; overrides: Partial<ViewSettings> }>([
    { key: 'game', overrides: {} },
    {
      key: 'unlit',
      overrides: {
        lighting: 'unlit',
        post: {
          ...SHARED_DEFAULTS.post,
          enabled: false,
          colorGrading: false,
          bloom: false,
          posterize: false,
          brightness: 0,
        },
        liquids: { enabled: true, settle: true, shading: 'flat' },
        wallhole: 'flat',
        wwmr: 'off',
      },
    },
    {
      key: 'dark',
      overrides: {
        ambientBoost: 0.7,
        lightIntensity: 1.3,
        post: { ...SHARED_DEFAULTS.post, bloomIntensity: 0.6, brightness: 0.25 },
      },
    },
    {
      key: 'terrain',
      overrides: {
        ambientBoost: 0.2,
        groups: {
          creatures: false,
          corpses: false,
          plants: false,
          items: false,
          traders: false,
          dangers: false,
          notes: false,
          scenery: false,
        },
      },
    },
  ])('applies and persists all $key settings', async ({ key, overrides }) => {
    const nonVisual = {
      objectSource: 'local',
      hostSyncedOverlay: true,
      objectHover: true,
      syncOverlay: true,
      showPlayerNames: false,
    }
    const { setItem } = stubStorage({
      version: 1,
      presetKey: 'game',
      custom: true,
      settings: {
        ...nonVisual,
        lighting: key === 'unlit' ? 'game' : 'unlit',
        ambientBoost: 0.5,
        lightIntensity: 0.9,
        post: { bloomIntensity: 1.6, posterizeSteps: 12, brightness: 0.8 },
        liquids: { enabled: false, settle: false },
        wallhole: 'layer',
        wwmr: 'perPoint',
        inactiveObjects: 'asExported',
        otherPlayers: false,
        observer: 'hide',
        terrain: false,
        backgroundWalls: false,
        lights: false,
        groups: { players: false, creatures: true },
        types: { 'players/observer': false },
        background: { followExport: false, color: [10, 20, 30] },
        minification: 'pixel',
      },
    })
    const { applyPreset, bindViewSettingsApplier, presetState, viewSettings } = await reloadStore()
    const apply = vi.fn()
    bindViewSettingsApplier(apply)

    applyPreset(key)

    const expected = { ...SHARED_DEFAULTS, ...overrides, ...nonVisual }
    expect(viewSettings).toEqual(expected)
    expect(presetState).toEqual({ activePreset: key, custom: false })
    expect(apply).toHaveBeenCalledExactlyOnceWith(expected)
    expect(setItem).toHaveBeenCalledTimes(1)
    expect(setItem.mock.calls[0][0]).toBe(STORAGE_KEY)
    expect(JSON.parse(setItem.mock.calls[0][1])).toEqual({
      version: 1,
      presetKey: key,
      custom: false,
      settings: expected,
    })
  })

  it('resets custom visual settings to the game preset', async () => {
    stubStorage(undefined)
    const { applyPreset, presetState, resetViewSettings, updateViewSettings, viewSettings } =
      await reloadStore()
    applyPreset('dark')
    updateViewSettings((settings) => {
      settings.post.posterizeSteps = 8
      settings.groups.creatures = false
    })

    resetViewSettings()

    expect(presetState).toEqual({ activePreset: 'game', custom: false })
    expect(viewSettings).toEqual(SHARED_DEFAULTS)
  })

  it.each([
    ['legacy custom', {}, null, true],
    ['invalid', { presetKey: 'constructor', custom: 'true' }, null, true],
    ['custom without a base', { presetKey: null, custom: true }, null, true],
    ['selected preset', { presetKey: 'unlit', custom: false }, 'unlit', false],
  ] as const)('loads %s preset metadata', async (_, metadata, activePreset, custom) => {
    stubStorage({ version: 1, ...metadata, settings: { terrain: false } })
    const { presetState, viewSettings } = await reloadStore()
    expect(presetState).toEqual({ activePreset, custom })
    expect(viewSettings.terrain).toBe(false)
    expect(viewSettings.objectHover).toBe(false)
  })

  it('keeps the game preset for legacy defaults with non-preset preferences', async () => {
    const settings = {
      ...SHARED_DEFAULTS,
      objectSource: 'local',
      hostSyncedOverlay: true,
      objectHover: true,
      syncOverlay: true,
      showPlayerNames: false,
    }
    stubStorage({ version: 1, settings })

    const { presetState, viewSettings } = await reloadStore()

    expect(presetState).toEqual({ activePreset: 'game', custom: false })
    expect(viewSettings).toEqual(settings)
  })

  it('infers a custom preset from a nested legacy override', async () => {
    stubStorage({ version: 1, settings: { post: { bloom: false } } })

    const { presetState, viewSettings } = await reloadStore()

    expect(presetState).toEqual({ activePreset: null, custom: true })
    expect(viewSettings.post.bloom).toBe(false)
  })

  it('preserves the explicit custom flag even when legacy settings match game defaults', async () => {
    stubStorage({ version: 1, custom: true, settings: SHARED_DEFAULTS })

    const { presetState } = await reloadStore()

    expect(presetState).toEqual({ activePreset: null, custom: true })
  })
})
