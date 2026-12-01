import { describe, expect, it } from 'vitest'
import { MapGesture } from '../src/lib/map-gesture'

const at = (pointerId: number, clientX: number, clientY: number, pointerType = 'touch') => ({
  pointerId,
  clientX,
  clientY,
  pointerType,
})

describe('canvas pointer gestures', () => {
  it('moves the original midpoint to the new one and scales by finger separation', () => {
    const g = new MapGesture()
    g.begin(at(1, 10, 10))
    g.begin(at(2, 30, 10))
    g.move(at(1, 20, 20))
    g.move(at(2, 60, 20))
    expect(g.takeMotion()).toEqual({ from: { x: 20, y: 10 }, to: { x: 40, y: 20 }, factor: 2 })
    g.move(at(1, 23, 25))
    g.move(at(2, 63, 25))
    expect(g.takeMotion()).toEqual({ from: { x: 40, y: 20 }, to: { x: 43, y: 25 }, factor: 1 })
    expect(g.takeMotion()).toBeNull()
  })

  it('rebases an additional contact before it replaces either finger, then continues with one', () => {
    const g = new MapGesture()
    g.begin(at(1, 0, 0))
    g.begin(at(2, 10, 0))
    g.begin(at(3, 100, 0))
    g.move(at(3, 30, 0))
    expect(g.takeMotion()).toBeNull()
    expect(g.end(1, false)).toBe(false)
    g.move(at(3, 40, 0))
    expect(g.takeMotion()).toEqual({ from: { x: 20, y: 0 }, to: { x: 25, y: 0 }, factor: 1.5 })
    expect(g.end(2, true)).toBe(false)
    g.move(at(3, 42, 3))
    expect(g.takeMotion()).toEqual({ from: { x: 40, y: 0 }, to: { x: 42, y: 3 }, factor: 1 })
    expect(g.end(3, true)).toBe(false)
    expect(g.active).toBe(false)
  })

  it('keeps mouse/touch separate and only selects a single uncancelled tap inside the threshold', () => {
    const g = new MapGesture()
    expect(g.begin(at(1, 5, 5, 'mouse'))).toBe(true)
    expect(g.begin(at(2, 9, 9))).toBe(false)
    g.move(at(1, 9, 8, 'mouse'))
    g.takeMotion()
    expect(g.end(1, true)).toBe(true)
    g.begin(at(3, 0, 0))
    g.move(at(3, 8, 0))
    g.move(at(3, 0, 0))
    g.takeMotion()
    expect(g.end(3, true)).toBe(false)
    g.begin(at(4, 2, 2))
    expect(g.end(4, false)).toBe(false)
  })

  it('ignores singular scales and suppresses a pick even when two fingers only tap', () => {
    const g = new MapGesture()
    g.begin(at(1, 20, 30))
    g.begin(at(2, 20, 30))
    g.move(at(2, 24, 30))
    expect(g.takeMotion()?.factor).toBe(1)
    expect(g.end(1, true)).toBe(false)
    expect(g.end(2, true)).toBe(false)
    g.begin(at(1, 5, 5))
    g.begin(at(2, 15, 5))
    expect(g.end(2, true)).toBe(false)
    expect(g.end(1, true)).toBe(false)
  })
})
