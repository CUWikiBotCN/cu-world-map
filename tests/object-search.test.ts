import { beforeEach, describe, expect, it } from 'vitest'
import {
  indexObjectNames,
  nameSource,
  pickedName,
  setObjectLabels,
  worldFluidLabel,
} from '../src/lib/object-labels'
import { objectGroups, setGroupResults } from '../src/lib/object-search'
import { loadViewSettings } from '../src/lib/stores/view-settings.svelte'
import type { ExportNames, NameEntry } from '../src/types'

const counts = { 'items/torch': 3, 'items/rope': 5, 'plants/fern': 7 }
const groups = { items: 8, plants: 7 }
const keys = (query: string) =>
  objectGroups(counts, groups, query).flatMap((group) => group.types.map((type) => type.key))

describe('map and list object search', () => {
  beforeEach(() => setObjectLabels({ torch: '火把', rope: '绳索', fern: '蕨类' }))
  it('uses Chinese labels, normalized base names and group names', () => {
    expect(keys('火把')).toEqual(['items/torch'])
    expect(keys(' ToRCH ')).toEqual(['items/torch'])
    expect(keys('Torch (14)')).toEqual(['items/torch'])
    expect(keys('物品')).toEqual(['items/rope', 'items/torch'])
    expect(keys('ITEMS')).toEqual(keys('物品'))
    expect(keys('abcxyz')).toEqual([])
    expect(keys('  ')).toHaveLength(3)
  })
  it('groups by current ID, displays the exact language key and keeps peer labels separate', () => {
    const ref = { ns: 'buildings', key: 'Special/Trader', id: 'trader2' }
    const index = indexObjectNames(
      new Map([
        [1, ['TraderPrefab', { ...ref, text: 'CuweLabel' }]],
        [2, ['TraderPrefab', ref]],
      ]),
    )
    const buildings = new Map<string, NameEntry>([[ref.key, { text: 'Survivor' }]])
    const names: ExportNames = {
      language: 'EN',
      entries: new Map([
        ['main', new Map([[ref.key, { text: 'Wrong namespace' }]])],
        ['buildings', buildings],
        ['other', new Map([['redsludge', { text: 'Red sludge' }]])],
      ]),
      fluids: new Map([['7', { ns: 'other', key: 'redsludge' }]]),
    }
    const type = 'items/buildings/trader2'
    for (const query of ['Survivor', 'TraderPrefab', 'trader2', 'Special/Trader']) {
      expect(objectGroups({ [type]: 2 }, { items: 2 }, query, names, index)[0].types[0].name).toBe(
        'Survivor',
      )
    }
    const hit = {
      id: 1,
      name: '',
      base_name: 'TraderPrefab',
      group: 'items',
      type_key: type,
      x: 0,
      y: 0,
    }
    expect(pickedName(hit, names, index)).toBe('CuweLabel')
    expect(pickedName({ ...hit, id: 2 }, names, index)).toBe('Survivor')
    expect(worldFluidLabel('redsludge', 7, names)).toBe('Red sludge')
    buildings.set(ref.key, { text: '???', from: 'mod' })
    expect(pickedName({ ...hit, id: 2 }, names, index)).toBe('???')
    expect(nameSource(names, ref)).toContain('语言未知')
    buildings.set(ref.key, { text: ref.key, missing: true })
    expect(pickedName({ ...hit, id: 2 }, names, index)).toBe(ref.key)
    expect(nameSource(names, ref)).toContain('游戏无译名')
    buildings.delete(ref.key)
    expect(nameSource(names, ref)).not.toContain('游戏无译名')
  })

  it('preserves unrelated type visibility for filtered bulk actions', () => {
    const settings = loadViewSettings()
    const [result] = objectGroups(counts, groups, '火把')
    setGroupResults(settings, result, false)
    expect(settings.types).toEqual({ 'items/torch': false })
    expect(settings.groups).toEqual({})
    settings.groups.items = false
    setGroupResults(settings, result, true)
    expect(settings.groups.items).toBe(true)
    expect(settings.types).toEqual({ 'items/torch': true, 'items/rope': false })
  })
})
