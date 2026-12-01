<script lang="ts">
import { zh } from '../strings/zh'
import type { WebgpuStatus } from '../webgpu'

let { webgpu }: { webgpu: WebgpuStatus } = $props()
</script>

<footer class="map-status">
  <span class="gpu" class:off={webgpu === 'missing'}>
    {zh.status.webgpu[webgpu]}
  </span>
  <span>
    <span class="notice">{zh.status.notice}</span>
    <a href="https://github.com/Werewolf-Wu/cu-world-map" target="_blank" rel="noreferrer">
      {zh.status.sourceAndLicense}
    </a>
  </span>
</footer>

<style>
  a {
    color: var(--text);
    text-decoration-color: var(--border);
  }
  .gpu.off {
    color: var(--warning);
  }
  @media (max-width: 520px) {
    .notice {
      display: none;
    }
  }
</style>
