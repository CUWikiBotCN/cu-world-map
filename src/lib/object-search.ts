import type { ExportNames } from '../types'
import type { ViewSettings } from './generated/ViewSettings'
import { type ObjectNameIndex, sharedTypeLabel } from './object-labels'
import { zh } from './strings/zh'

export function objectGroups(
  typeCounts: Record<string, number>,
  groupCounts: Record<string, number>,
  query: string,
  names?: ExportNames | null,
  index?: ObjectNameIndex,
) {
  const needle = query.trim().toLowerCase()
  // Exported instance names may include the numeric suffix removed by the Rust type catalog.
  const baseNeedle = needle.replace(/ \(\d+\)$/, '')
  return Object.entries(zh.display.groups)
    .map(([id, label]) => {
      const allTypes = Object.entries(typeCounts)
        .filter(([key]) => key.startsWith(`${id}/`))
        .map(([key, count]) => {
          const baseName = key.slice(id.length + 1)
          const type = names ? index?.types.get(baseName) : undefined
          const aliases = type ? [...type.prefabs, type.ref.key || '', type.ref.id || ''] : []
          return {
            key,
            baseName,
            aliases,
            currentId: type?.ref.id,
            name: sharedTypeLabel(type, baseName, names),
            count,
          }
        })
        .sort((a, b) => b.count - a.count)
      const groupMatch = id.includes(needle) || label.includes(needle)
      const types = groupMatch
        ? allTypes
        : allTypes.filter(
            (type) =>
              type.baseName.toLowerCase().includes(baseNeedle) ||
              type.name.toLowerCase().includes(needle) ||
              type.aliases.some((alias) => alias.toLowerCase().includes(baseNeedle)),
          )
      return { id, label, count: groupCounts[id] ?? 0, groupMatch, allTypes, types }
    })
    .filter((group) => group.groupMatch || group.types.length)
}

export function setGroupResults(
  settings: ViewSettings,
  group: ReturnType<typeof objectGroups>[number],
  on: boolean,
) {
  if (group.groupMatch) {
    settings.groups[group.id] = on
  } else if (on && settings.groups[group.id] === false) {
    for (const type of group.allTypes) settings.types[type.key] = false
    settings.groups[group.id] = true
  }
  for (const type of group.types) settings.types[type.key] = on
}
