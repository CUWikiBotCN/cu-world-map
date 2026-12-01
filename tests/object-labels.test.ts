import { readFileSync } from 'node:fs'
import { beforeEach, describe, expect, it } from 'vitest'
import {
  knownObjectLabel,
  objectGroupLabel,
  objectTypeLabel,
  setObjectLabels,
} from '../src/lib/object-labels'

const config = JSON.parse(
  readFileSync(new URL('../public/config/type-labels.json', import.meta.url), 'utf8'),
)

describe('viewer object names', () => {
  beforeEach(() => setObjectLabels(config))

  it('resolves instance suffixes and Together resource names to the same description', () => {
    expect(objectTypeLabel('MedCrate (1)')).toBe('医疗箱')
    expect(objectTypeLabel('SyncInfo(Building, id: 12, res: medcrate)')).toBe('医疗箱')
    expect(objectTypeLabel('character_example')).toBe('玩家角色')
    expect(objectGroupLabel('containers')).toBe('箱子与容器')
  })

  it('keeps untranslated names visible and lists them as missing', () => {
    expect(objectTypeLabel('UnknownProperName')).toBe('UnknownProperName（待译）')
    expect(knownObjectLabel('UnknownProperName')).toBeUndefined()
  })

  it('uses edited labels and retains the last valid dictionary after invalid edits', () => {
    setObjectLabels({ medcrate: '医疗物资箱' })
    expect(() => setObjectLabels({ crate: null })).toThrow()
    expect(objectTypeLabel('medcrate')).toBe('医疗物资箱')
  })
})
