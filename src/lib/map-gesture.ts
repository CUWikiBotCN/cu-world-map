type Point = { x: number; y: number }
type Contact = { previous: Point; current: Point }
type Sample = Pick<PointerEvent, 'pointerId' | 'pointerType' | 'clientX' | 'clientY'>

const midpoint = (a: Point, b: Point): Point => ({ x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 })
const distance = (a: Point, b: Point) => Math.hypot(a.x - b.x, a.y - b.y)

export class MapGesture {
  private contacts = new Map<number, Contact>()
  private pointerType = ''
  private tapOrigin: Point | null = null
  private moved = false

  get active() {
    return this.contacts.size > 0
  }

  pointerIds() {
    return this.contacts.keys()
  }

  has(id: number) {
    return this.contacts.has(id)
  }

  begin({ pointerId, pointerType, clientX, clientY }: Sample) {
    if (
      this.has(pointerId) ||
      (this.active && (pointerType !== 'touch' || this.pointerType !== 'touch'))
    ) {
      return false
    }
    const point = { x: clientX, y: clientY }
    this.tapOrigin = this.active ? null : point
    this.pointerType = pointerType
    this.contacts.set(pointerId, { previous: point, current: point })
    return true
  }

  move({ pointerId, clientX, clientY }: Sample) {
    const contact = this.contacts.get(pointerId)
    if (!contact || (contact.current.x === clientX && contact.current.y === clientY)) return
    if (
      this.tapOrigin &&
      (Math.abs(clientX - this.tapOrigin.x) > 4 || Math.abs(clientY - this.tapOrigin.y) > 4)
    ) {
      this.tapOrigin = null
    }
    contact.current = { x: clientX, y: clientY }
    this.moved = true
  }

  // Browsers deliver each finger's move separately. Compare both contacts from the same
  // pair of frames so a parallel drag does not zoom briefly or hit a zoom limit.
  takeMotion() {
    if (!this.moved) return null
    this.moved = false
    const [first, second] = this.contacts.values()
    if (!first) return null
    let from = first.previous
    let to = first.current
    let factor = 1
    if (second) {
      const oldDistance = distance(from, second.previous)
      const newDistance = distance(to, second.current)
      if (oldDistance >= 1 && newDistance >= 1) factor = newDistance / oldDistance
      from = midpoint(from, second.previous)
      to = midpoint(to, second.current)
    }
    // Rebase extra fingers too, in case one becomes part of the pair on the next lift.
    for (const contact of this.contacts.values()) contact.previous = contact.current
    return from.x === to.x && from.y === to.y && factor === 1 ? null : { from, to, factor }
  }

  end(id: number, released: boolean) {
    const removed = this.contacts.delete(id)
    const tap = removed && released && this.tapOrigin !== null
    if (removed) this.tapOrigin = null
    return tap
  }
}
