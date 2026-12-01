export type WebgpuStatus = 'checking' | 'available' | 'missing'

export async function detectWebgpu(): Promise<Exclude<WebgpuStatus, 'checking'>> {
  const gpu = (
    navigator as Navigator & {
      gpu?: { requestAdapter(): Promise<unknown | null> }
    }
  ).gpu
  if (!gpu) return 'missing'
  try {
    return (await gpu.requestAdapter()) ? 'available' : 'missing'
  } catch {
    return 'missing'
  }
}
