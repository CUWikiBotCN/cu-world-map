import { beforeEach, describe, expect, it } from 'vitest'
import { setObjectLabels } from '../src/lib/object-labels'
import { objectGroups, setGroupResults } from '../src/lib/object-search'
import { loadViewSettings } from '../src/lib/stores/view-settings.svelte'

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
