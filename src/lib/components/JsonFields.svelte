<script lang="ts">
import type { Json } from '../inspection'

let { value }: { value: Json } = $props()
</script>
{#snippet field(name: string, item: Json)}
  {#if typeof item === 'object' && item !== null}
    <details><summary>{name} ({Object.keys(item).length})</summary>
      <div class="children">{#each Object.entries(item) as [key, child]}{@render field(key, child)}{/each}</div>
    </details>
  {:else}<div class="pair"><span>{name}</span> <code>{String(item)}</code></div>{/if}
{/snippet}
{#if typeof value === 'object' && value !== null}
  {#each Object.entries(value) as [key, child]}{@render field(key, child)}{/each}
{:else}<code>{String(value)}</code>{/if}
<style>
  .children { margin-inline-start: .8rem; border-left: 1px solid var(--border); padding-inline-start: .5rem; }
  .pair { display: flex; justify-content: space-between; gap: .6rem; }
  .pair span { color: var(--muted); }
  code, summary { overflow-wrap: anywhere; }
</style>
