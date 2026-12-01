<script lang="ts">
import type { SyncPick } from '../../types'
import { zh } from '../strings/zh'

let { cell }: { cell: SyncPick } = $props()
const { hover } = zh.map
</script>

<strong>{hover.syncCell} {cell.cx}, {cell.cy}{cell.in_region ? ` · ${hover.current}` : ''}</strong>
<span>
  {#if !cell.log_installed}
    {hover.unavailable}
  {:else if cell.seconds_ago == null}
    {hover.unchecked}
  {:else}
    {cell.seconds_ago} {hover.secondsAgo} · {cell.source === 'assistant' ? hover.assistant : hover.together}
  {/if}
</span>
