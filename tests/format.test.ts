import { describe, expect, it } from 'vitest'
import { formatBytes, formatCount, formatTimestamp } from '../src/lib/format'

describe('formatBytes', () => {
  it('uses binary units', () => {
    expect(formatBytes(0)).toBe('0 B')
    expect(formatBytes(1024)).toBe('1.0 KiB')
    expect(formatBytes(1536)).toBe('1.5 KiB')
    expect(formatBytes(10 * 1024 * 1024)).toBe('10.0 MiB')
    expect(formatBytes(512 * 1024 * 1024)).toBe('512 MiB')
  })

  it('rejects invalid input', () => {
    expect(formatBytes(-1)).toBe('—')
    expect(formatBytes(Number.NaN)).toBe('—')
  })
})

describe('formatCount', () => {
  it('groups thousands', () => {
    expect(formatCount(1_048_576)).toBe('1,048,576')
  })
})

describe('formatTimestamp', () => {
  it('keeps unknown values readable', () => {
    expect(formatTimestamp(null)).toBe('—')
    expect(formatTimestamp('not a date')).toBe('not a date')
  })

  it('accepts the export timestamp', () => {
    expect(formatTimestamp('2026-11-28T12:00:00Z')).not.toBe('—')
  })
})
