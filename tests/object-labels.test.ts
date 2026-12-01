import { readFileSync } from 'node:fs'
import { beforeEach, describe, expect, it } from 'vitest'
import {
  fluidLabel,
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
    expect(objectTypeLabel('MedCrate (1)')).toBe('医疗物资箱')
    expect(objectTypeLabel('SyncInfo(Building, id: 12, res: medcrate)')).toBe('医疗物资箱')
    expect(objectTypeLabel('character_example')).toBe('玩家角色')
    expect(objectGroupLabel('containers')).toBe('箱子与容器')
  })

  it('resolves world fluids while preserving custom and exported names', () => {
    expect(fluidLabel('groundwater', 1)).toBe('水')
    expect(fluidLabel('', 6)).toBe('岩浆')
    expect(fluidLabel('redsludge', 7)).toBe('猩红垢泥')
    expect(fluidLabel('acid', 2)).toBe('acid')
    expect(fluidLabel('mylake', 8, 'Custom lake')).toBe('Custom lake')
  })

  it('keeps untranslated names visible and lists them as missing', () => {
    expect(objectTypeLabel('UnknownProperName')).toBe('UnknownProperName（待译）')
    expect(knownObjectLabel('UnknownProperName')).toBeUndefined()
  })

  it('uses edited labels and retains the last valid dictionary after invalid edits', () => {
    setObjectLabels({ medcrate: '自定义医疗箱' })
    expect(() => setObjectLabels({ crate: null })).toThrow()
    expect(objectTypeLabel('medcrate')).toBe('自定义医疗箱')
  })
})
