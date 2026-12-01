<script lang="ts">
import type { WebgpuStatus } from '../webgpu'

let { webgpu }: { webgpu: WebgpuStatus } = $props()
</script>

<footer>
  <span>
    非官方工具 · AGPL-3.0-or-later ·
    <a href="https://github.com/Werewolf-Wu/cu-world-map" target="_blank" rel="noreferrer">
      源码与许可证
    </a>
  </span>
  <span class="gpu" class:on={webgpu === 'available'} class:off={webgpu === 'missing'}>
    {webgpu === 'checking'
      ? '检查 WebGPU…'
      : webgpu === 'available'
        ? 'WebGPU 可用'
        : 'WebGPU 不可用'}
  </span>
</footer>

<style>
  footer {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 0.6rem 1rem;
    margin-top: 2.5rem;
    padding-top: 1rem;
    border-top: 1px solid var(--border);
    color: var(--muted);
    font-size: 0.8rem;
  }

  .gpu.on {
    color: var(--accent);
  }

  .gpu.off {
    color: var(--warning);
  }
</style>
