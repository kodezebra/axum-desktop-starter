<script lang="ts">
  import { Dialog } from 'bits-ui';
  import { X } from 'lucide-svelte';
  import type { Snippet } from 'svelte';

  let {
    open = $bindable(false),
    title,
    description = '',
    children,
  }: { open?: boolean; title: string; description?: string; children: Snippet } = $props();
</script>

<Dialog.Root bind:open>
  <Dialog.Portal>
    <Dialog.Overlay class="fixed inset-0 z-40 bg-black/50" />
    <Dialog.Content
      class="fixed top-1/2 left-1/2 z-50 max-h-[88vh] w-[min(92vw,580px)] -translate-x-1/2 -translate-y-1/2 overflow-y-auto rounded-xl border p-5 shadow-xl"
      style="background:var(--surface);border-color:var(--border);color:var(--ink)"
    >
      <div class="mb-4 flex items-start gap-3">
        <div class="min-w-0 flex-1">
          <Dialog.Title class="text-lg font-semibold">{title}</Dialog.Title>
          <Dialog.Description class="sr-only">{description || title}</Dialog.Description>
        </div>
        <Dialog.Close class="btn px-2" aria-label="Close"><X size={16} /></Dialog.Close>
      </div>
      {@render children()}
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
