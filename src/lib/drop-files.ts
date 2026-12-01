import type { Action } from 'svelte/action'

type DropOptions = {
  onFile: (file: File | undefined) => void
  onActive: (active: boolean) => void
}

function hasFiles(event: DragEvent): boolean {
  return event.dataTransfer?.types.includes('Files') ?? false
}

/** Window-wide file drop target; ignores non-file drags. */
export const dropFiles: Action<HTMLElement, DropOptions> = (_node, initial) => {
  let options = initial

  const dragover = (event: DragEvent) => {
    if (!hasFiles(event)) return
    event.preventDefault()
    options.onActive(true)
  }
  const dragleave = (event: DragEvent) => {
    if (!hasFiles(event)) return
    if (event.relatedTarget === null) options.onActive(false)
  }
  const drop = (event: DragEvent) => {
    if (!hasFiles(event)) return
    event.preventDefault()
    options.onActive(false)
    options.onFile(event.dataTransfer?.files?.[0])
  }
  const dragend = () => options.onActive(false)

  window.addEventListener('dragover', dragover)
  window.addEventListener('dragleave', dragleave)
  window.addEventListener('drop', drop)
  window.addEventListener('dragend', dragend)

  return {
    update(next: DropOptions) {
      options = next
    },
    destroy() {
      window.removeEventListener('dragover', dragover)
      window.removeEventListener('dragleave', dragleave)
      window.removeEventListener('drop', drop)
      window.removeEventListener('dragend', dragend)
    },
  }
}
