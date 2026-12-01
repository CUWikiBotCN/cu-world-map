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

const SETTINGS_STORAGE_KEY = 'cu-world-map:view-settings:v1'
const STORAGE_VERSION = 1
export const FULLBRIGHT_AMBIENT_BOOST = 0.7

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
    syncOverlay: false,
    showPlayerNames: true,
  }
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
function sanitizeViewSettings(value: unknown): ViewSettings {
  const base = defaultViewSettings()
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
    syncOverlay: pickBool(value.syncOverlay, base.syncOverlay),
    showPlayerNames: pickBool(value.showPlayerNames, base.showPlayerNames),
  }
}

export function loadViewSettings(): ViewSettings {
  const base = defaultViewSettings()
  let store: Storage | null
  try {
    store = globalThis.localStorage ?? null
  } catch {
    return { ...base, showPlayerNames: false }
  }
  if (!store) return { ...base, showPlayerNames: false }
  let raw: string | null
  try {
    raw = store.getItem(SETTINGS_STORAGE_KEY)
  } catch {
    return { ...base, showPlayerNames: false }
  }
  if (!raw) return base
  try {
    const parsed: unknown = JSON.parse(raw)
    if (!isRecord(parsed) || parsed.version !== STORAGE_VERSION) return base
    return sanitizeViewSettings(parsed.settings)
  } catch {
    return base
  }
}

type Applier = (settings: ViewSettings) => void
let applier: Applier | null = null

export function bindViewSettingsApplier(next: Applier | null) {
  applier = next
}

export const viewSettings = $state<ViewSettings>(loadViewSettings())

function persistSettings(settings: ViewSettings) {
  try {
    globalThis.localStorage?.setItem(
      SETTINGS_STORAGE_KEY,
      JSON.stringify({ version: STORAGE_VERSION, presetKey: null, settings }),
    )
  } catch {
    // Storage can be unavailable in private windows; settings still work in memory.
  }
}

export function updateViewSettings(mutate: (settings: ViewSettings) => void) {
  mutate(viewSettings)
  const next = $state.snapshot(viewSettings) as ViewSettings
  applier?.(next)
  persistSettings(next)
}
