<script lang="ts">
import { zh } from '../strings/zh'
import type { WebgpuStatus } from '../webgpu'

let { webgpu }: { webgpu: WebgpuStatus } = $props()
</script>

<footer>
  <span>
    {zh.status.notice}
    <a href="https://github.com/Werewolf-Wu/cu-world-map" target="_blank" rel="noreferrer">
      {zh.status.sourceAndLicense}
    </a>
  </span>
  <span class="gpu" class:on={webgpu === 'available'} class:off={webgpu === 'missing'}>
    {zh.status.webgpu[webgpu]}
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
