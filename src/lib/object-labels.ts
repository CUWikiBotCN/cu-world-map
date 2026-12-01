import type { ExportNames, NameRef, PickObjectView } from '../types'
import { zh } from './strings/zh'

let labels = new Map<string, string>()
let loading: Promise<void> | undefined

export function setObjectLabels(config: unknown) {
  if (!config || typeof config !== 'object' || Array.isArray(config)) {
    throw new Error('类型说明名配置必须是名称到中文说明名的映射')
  }
  const next = new Map<string, string>()
  for (const [key, label] of Object.entries(config)) {
    if (!key.trim() || typeof label !== 'string' || !label.trim()) {
      throw new Error('类型说明名配置含有空名称或无效的说明名')
    }
    next.set(key.trim().toLowerCase(), label.trim())
  }
  labels = next
}

export async function loadObjectLabels(): Promise<void> {
  loading ??= fetch(`${import.meta.env.BASE_URL}config/type-labels.json`, { cache: 'no-cache' })
    .then(async (response) => {
      if (!response.ok) throw new Error(`HTTP ${response.status}`)
      setObjectLabels(await response.json())
    })
    .catch((cause) => {
      loading = undefined
      throw cause
    })
  return loading
}

export function knownObjectLabel(baseName: string): string | undefined {
  const key = baseName
    .trim()
    .toLowerCase()
    .replace(/ \(\d+\)$/, '')
  // Together can wrap a resource name with a per-instance network identifier.
  const resource = /^syncinfo\([^,]+,\s*id:\s*\d+,\s*res:\s*(.+)\)$/.exec(key)?.[1]
  return (
    labels.get(key) ?? labels.get(resource ?? (key.startsWith('character_') ? 'character' : key))
  )
}

export function objectTypeLabel(baseName: string): string {
  return knownObjectLabel(baseName) ?? `${baseName}（${zh.display.pendingLabel}）`
}

export function objectGroupLabel(group: string): string {
  if (group === 'background') return zh.display.special.backgroundWalls
  return Object.hasOwn(zh.display.groups, group)
    ? zh.display.groups[group as keyof typeof zh.display.groups]
    : group
}

/** Resolve a picked world fluid. Its collection item ID can be empty or differ from the world key. */
export function fluidLabel(
  id: string | null | undefined,
  value: number,
  exportedName?: string,
): string {
  if (value === 0) return ''
  if (exportedName?.trim()) return exportedName.trim()
  if (!id) return value === 6 ? zh.fluids.magma : `#${value}`
  return Object.hasOwn(zh.fluids, id) ? zh.fluids[id as keyof typeof zh.fluids] : id
}

export interface TypeName {
  ref: NameRef
  prefabs: Set<string>
}
export interface ObjectNameIndex {
  instances: Map<number, [string, NameRef]>
  types: Map<string, TypeName>
}

export function indexObjectNames(instances: ObjectNameIndex['instances']): ObjectNameIndex {
  const types = new Map<string, TypeName>()
  for (const [prefab, ref] of instances.values()) {
    if (!ref.ns || !ref.key) continue
    const identity = `${ref.ns}/${ref.id || ref.key}`
    let type = types.get(identity)
    if (!type) {
      type = { ref: { ns: ref.ns, key: ref.key, id: ref.id }, prefabs: new Set() }
      types.set(identity, type)
    }
    type.prefabs.add(prefab)
  }
  return { instances, types }
}

export function nameEntry(names?: ExportNames | null, ref?: NameRef | null) {
  return ref?.ns && ref.key ? names?.entries.get(ref.ns)?.get(ref.key) : undefined
}

function exportText(names?: ExportNames | null, ref?: NameRef | null) {
  if (!names || !ref) return undefined
  if (ref.text?.trim()) return ref.text
  const entry = nameEntry(names, ref)
  return entry && !entry.missing && entry.text.trim() ? entry.text : undefined
}

export function sharedTypeLabel(
  type: TypeName | undefined,
  base: string,
  names?: ExportNames | null,
) {
  if (!type || !names) return objectTypeLabel(base)
  const ref = type.ref
  const text = exportText(names, ref) ?? knownObjectLabel(ref.id || ref.key || '')
  if (text) return text
  for (const prefab of type.prefabs) {
    const local = knownObjectLabel(prefab)
    if (local) return local
  }
  return ref.key || base
}

export function pickedName(
  hit: PickObjectView,
  names?: ExportNames | null,
  index?: ObjectNameIndex,
) {
  const identity = hit.type_key.slice(hit.group.length + 1)
  const instance = index?.instances.get(hit.id)
  if (names && instance) {
    const [prefab, ref] = instance
    return (
      exportText(names, ref) ??
      knownObjectLabel(ref.id || ref.key || '') ??
      knownObjectLabel(prefab) ??
      ref.key ??
      prefab
    )
  }
  return sharedTypeLabel(index?.types.get(identity), identity, names)
}

export function worldFluidLabel(
  id: string | null | undefined,
  value: number,
  names?: ExportNames | null,
  modName?: string,
) {
  if (!value) return ''
  const ref = names?.fluids.get(String(value))
  return exportText(names, ref) ?? fluidLabel(id || ref?.key, value, modName)
}

export function nameSource(names?: ExportNames | null, ref?: NameRef | null) {
  if (!names || !ref) return ''
  const entry = nameEntry(names, ref)
  const source = [ref.ns && ref.key ? `${ref.ns}:${ref.key}` : '', ref.id, ref.mod]
  if (ref.text?.trim()) source.push('导出覆盖文本')
  else if (entry?.from === 'mod') source.push('模组后备文本（语言未知）')
  if (entry?.missing) source.push('游戏无译名')
  return source.filter(Boolean).join(' · ')
}
