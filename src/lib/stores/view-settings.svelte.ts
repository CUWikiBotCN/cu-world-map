import type { BackgroundSettings } from '../generated/BackgroundSettings'
import type { InactiveObjects } from '../generated/InactiveObjects'
import type { LightingMode } from '../generated/LightingMode'
import type { LiquidSettings } from '../generated/LiquidSettings'
import type { LiquidShading } from '../generated/LiquidShading'
import type { Minification } from '../generated/Minification'
import type { ObjectSource } from '../generated/ObjectSource'
import type { ObserverMode } from '../generated/ObserverMode'
import type { PostSettings } from '../generated/PostSettings'
import type { ViewSettings } from '../generated/ViewSettings'
import type { WallholeMode } from '../generated/WallholeMode'
import type { WwmrMode } from '../generated/WwmrMode'
import { zh } from '../strings/zh'

const SETTINGS_STORAGE_KEY = 'cu-world-map:view-settings:v1'
const STORAGE_VERSION = 1
export const FULLBRIGHT_AMBIENT_BOOST = 0.7

export const PRESET_LABELS = zh.presets

export type PresetKey = keyof typeof PRESET_LABELS

type PresetState = { activePreset: PresetKey | null; custom: boolean }

const LIGHTING: readonly LightingMode[] = ['game', 'unlit']
const LIQUID_SHADING: readonly LiquidShading[] = ['game', 'flat']
const WALLHOLE: readonly WallholeMode[] = ['viewport', 'layer', 'flat']
const WWMR: readonly WwmrMode[] = ['native', 'perPoint', 'off']
const INACTIVE: readonly InactiveObjects[] = ['asGame', 'asExported']
const OBSERVER: readonly ObserverMode[] = ['auto', 'show', 'hide']
const MINIFICATION: readonly Minification[] = ['smooth', 'pixel']
const OBJECT_SOURCE: readonly ObjectSource[] = ['all', 'hostSynced', 'local']

function defaultViewSettings(): ViewSettings {
  return {
    lighting: 'game',
    ambientBoost: 0,
    lightIntensity: 1,
    post: {
      enabled: true,
      colorGrading: true,
      bloom: true,
      bloomIntensity: 1,
      posterize: true,
      posterizeSteps: null,
      brightness: null,
    },
    liquids: { enabled: true, settle: true, shading: 'game' },
    wallhole: 'viewport',
    wwmr: 'native',
    inactiveObjects: 'asGame',
    otherPlayers: true,
    objectSource: 'all',
    hostSyncedOverlay: false,
    observer: 'auto',
    terrain: true,
    backgroundWalls: true,
    lights: true,
    groups: {},
    types: {},
    background: { followExport: true, color: null },
    minification: 'smooth',
    objectHover: false,
    syncOverlay: false,
    showPlayerNames: true,
  }
}

function createPreset(key: PresetKey): ViewSettings {
  const settings = defaultViewSettings()
  switch (key) {
    case 'game':
      break
    case 'unlit':
      settings.lighting = 'unlit'
      settings.post.enabled = false
      settings.post.colorGrading = false
      settings.post.bloom = false
      settings.post.posterize = false
      settings.post.brightness = 0
      settings.liquids.shading = 'flat'
      settings.wallhole = 'flat'
      settings.wwmr = 'off'
      break
    case 'dark':
      settings.ambientBoost = FULLBRIGHT_AMBIENT_BOOST
      settings.lightIntensity = 1.3
      settings.post.bloomIntensity = 0.6
      settings.post.brightness = 0.25
      break
    case 'terrain':
      settings.ambientBoost = 0.2
      settings.groups = {
        creatures: false,
        corpses: false,
        plants: false,
        items: false,
        traders: false,
        dangers: false,
        notes: false,
        scenery: false,
      }
      break
  }
  return settings
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value)
}

function pickBool(value: unknown, fallback: boolean): boolean {
  return typeof value === 'boolean' ? value : fallback
}

function pickNumber(value: unknown, fallback: number, min: number, max: number): number {
  if (typeof value !== 'number' || !Number.isFinite(value)) return fallback
  return Math.min(max, Math.max(min, value))
}

function pickNullableNumber(
  value: unknown,
  fallback: number | null,
  min: number,
  max: number,
): number | null {
  if (value === null) return null
  if (typeof value !== 'number' || !Number.isFinite(value)) return fallback
  return Math.min(max, Math.max(min, value))
}

function pickInteger(value: unknown, fallback: number | null, min: number, max: number) {
  if (value === null) return null
  if (!Number.isInteger(value)) return fallback
  return Math.min(max, Math.max(min, value as number))
}

function pickEnum<T extends string>(value: unknown, allowed: readonly T[], fallback: T): T {
  return typeof value === 'string' && (allowed as readonly string[]).includes(value)
    ? (value as T)
    : fallback
}

function pickColor(value: unknown): [number, number, number] | null {
  if (!Array.isArray(value) || value.length !== 3) return null
  if (!value.every((channel) => Number.isInteger(channel) && channel >= 0 && channel <= 255)) {
    return null
  }
  return value as [number, number, number]
}

function pickVisibilityMap(value: unknown): Record<string, boolean> {
  if (!isRecord(value)) return {}
  return Object.fromEntries(
    Object.entries(value).filter((entry): entry is [string, boolean] => {
      return typeof entry[1] === 'boolean'
    }),
  )
}

/** Validate a stored or hand-written value, filling every missing field from the defaults. */
function sanitizeViewSettings(value: unknown, base: ViewSettings): ViewSettings {
  if (!isRecord(value)) return base
  const post = isRecord(value.post) ? value.post : {}
  const liquids = isRecord(value.liquids) ? value.liquids : {}
  const background = isRecord(value.background) ? value.background : {}
  const postBase: PostSettings = base.post
  const liquidsBase: LiquidSettings = base.liquids
  const backgroundBase: BackgroundSettings = base.background
  return {
    lighting: pickEnum(value.lighting, LIGHTING, base.lighting),
    ambientBoost: pickNumber(value.ambientBoost, base.ambientBoost, 0, 1),
    lightIntensity: pickNumber(value.lightIntensity, base.lightIntensity, 0, 2),
    post: {
      enabled: pickBool(post.enabled, postBase.enabled),
      colorGrading: pickBool(post.colorGrading, postBase.colorGrading),
      bloom: pickBool(post.bloom, postBase.bloom),
      bloomIntensity: pickNumber(post.bloomIntensity, postBase.bloomIntensity, 0, 2),
      posterize: pickBool(post.posterize, postBase.posterize),
      posterizeSteps: pickInteger(post.posterizeSteps, postBase.posterizeSteps, 2, 1024),
      brightness: pickNullableNumber(post.brightness, postBase.brightness, 0, 1),
    },
    liquids: {
      enabled: pickBool(liquids.enabled, liquidsBase.enabled),
      settle: pickBool(liquids.settle, liquidsBase.settle),
      shading: pickEnum(liquids.shading, LIQUID_SHADING, liquidsBase.shading),
    },
    wallhole: pickEnum(value.wallhole, WALLHOLE, base.wallhole),
    wwmr: pickEnum(value.wwmr, WWMR, base.wwmr),
    inactiveObjects: pickEnum(value.inactiveObjects, INACTIVE, base.inactiveObjects),
    otherPlayers: pickBool(value.otherPlayers, base.otherPlayers),
    objectSource: pickEnum(value.objectSource, OBJECT_SOURCE, base.objectSource),
    hostSyncedOverlay: pickBool(value.hostSyncedOverlay, base.hostSyncedOverlay),
    observer: pickEnum(value.observer, OBSERVER, base.observer),
    terrain: pickBool(value.terrain, base.terrain),
    backgroundWalls: pickBool(value.backgroundWalls, base.backgroundWalls),
    lights: pickBool(value.lights, base.lights),
    groups: pickVisibilityMap(value.groups),
    types: pickVisibilityMap(value.types),
    background: {
      followExport: pickBool(background.followExport, backgroundBase.followExport),
      color: pickColor(background.color),
    },
    minification: pickEnum(value.minification, MINIFICATION, base.minification),
    objectHover: pickBool(value.objectHover, base.objectHover),
    syncOverlay: pickBool(value.syncOverlay, base.syncOverlay),
    showPlayerNames: pickBool(value.showPlayerNames, base.showPlayerNames),
  }
}

function sameSetting(actual: unknown, expected: unknown): boolean {
  if (actual === expected) return true
  if (Array.isArray(actual) && Array.isArray(expected)) {
    return actual.length === expected.length && actual.every((value, i) => value === expected[i])
  }
  if (!isRecord(actual) || !isRecord(expected)) return false
  const entries = Object.entries(expected)
  return (
    Object.keys(actual).length === entries.length &&
    entries.every(([key, value]) => Object.hasOwn(actual, key) && sameSetting(actual[key], value))
  )
}

function matchesGamePreset(settings: ViewSettings, game: ViewSettings): boolean {
  return (Object.keys(game) as (keyof ViewSettings)[]).every((key) => {
    switch (key) {
      case 'objectSource':
      case 'hostSyncedOverlay':
      case 'objectHover':
      case 'syncOverlay':
      case 'showPlayerNames':
        return true
      default:
        return sameSetting(settings[key], game[key])
    }
  })
}

function readStoredViewSettings(): PresetState & { settings: ViewSettings } {
  const defaults = { settings: defaultViewSettings(), activePreset: null, custom: false }
  let raw: string | null
  try {
    const store = globalThis.localStorage
    if (!store) {
      defaults.settings.showPlayerNames = false
      return defaults
    }
    raw = store.getItem(SETTINGS_STORAGE_KEY)
  } catch {
    defaults.settings.showPlayerNames = false
    return defaults
  }
  if (!raw) return defaults
  try {
    const parsed: unknown = JSON.parse(raw)
    if (!isRecord(parsed) || parsed.version !== STORAGE_VERSION) return defaults
    const key = parsed.presetKey
    const settings = sanitizeViewSettings(parsed.settings, defaults.settings)
    const custom = parsed.custom === true
    if (typeof key === 'string' && Object.hasOwn(PRESET_LABELS, key)) {
      return { settings, activePreset: key as PresetKey, custom }
    }
    if (custom || !matchesGamePreset(settings, defaults.settings)) {
      return { settings, activePreset: null, custom: true }
    }
    return { settings, activePreset: 'game', custom: false }
  } catch {
    return defaults
  }
}

export function loadViewSettings(): ViewSettings {
  return readStoredViewSettings().settings
}

type Applier = (settings: ViewSettings) => void
let applier: Applier | null = null

export function bindViewSettingsApplier(next: Applier | null) {
  applier = next
}

const initial = readStoredViewSettings()
export const viewSettings = $state<ViewSettings>(initial.settings)
export const presetState = $state<PresetState>({
  activePreset: initial.activePreset,
  custom: initial.custom,
})

function applyAndPersistSettings() {
  const settings = $state.snapshot(viewSettings) as ViewSettings
  applier?.(settings)
  persistSettings(settings)
}

function persistSettings(settings: ViewSettings) {
  try {
    globalThis.localStorage?.setItem(
      SETTINGS_STORAGE_KEY,
      JSON.stringify({
        version: STORAGE_VERSION,
        presetKey: presetState.activePreset,
        custom: presetState.custom,
        settings,
      }),
    )
  } catch {
    // Storage can be unavailable in private windows; settings still work in memory.
  }
}

export function applyPreset(key: PresetKey) {
  const next = createPreset(key)
  next.objectSource = viewSettings.objectSource
  next.hostSyncedOverlay = viewSettings.hostSyncedOverlay
  next.objectHover = viewSettings.objectHover
  next.syncOverlay = viewSettings.syncOverlay
  next.showPlayerNames = viewSettings.showPlayerNames
  Object.assign(viewSettings, next)
  presetState.activePreset = key
  presetState.custom = false
  applyAndPersistSettings()
}

export function resetViewSettings() {
  applyPreset('game')
}

export function updateViewSettings(mutate: (settings: ViewSettings) => void) {
  mutate(viewSettings)
  presetState.custom = true
  applyAndPersistSettings()
}

export function setLiquidSettle(settle: boolean) {
  viewSettings.liquids.settle = settle
  presetState.custom = true
  persistSettings($state.snapshot(viewSettings) as ViewSettings)
}
