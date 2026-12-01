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
