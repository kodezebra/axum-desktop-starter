<script lang="ts">
  import { AlertDialog } from 'bits-ui';
  import type { Snippet } from 'svelte';

  let {
    open = $bindable(false),
    title,
    description = '',
    confirmLabel = 'Confirm',
    cancelLabel = 'Cancel',
    danger = false,
    onConfirm,
    children,
  }: {
    open?: boolean;
    title: string;
    description?: string;
    confirmLabel?: string;
    cancelLabel?: string;
    danger?: boolean;
    onConfirm?: () => void;
    children?: Snippet;
  } = $props();
</script>

<AlertDialog.Root bind:open>
  <AlertDialog.Portal>
    <AlertDialog.Overlay class="fixed inset-0 z-40 bg-black/50" />
    <AlertDialog.Content class="fixed top-1/2 left-1/2 z-50 max-h-[88vh] w-[min(92vw,440px)] -translate-x-1/2 -translate-y-1/2 overflow-y-auto rounded-xl border border-border bg-surface p-5 text-ink shadow-xl">
      <AlertDialog.Title class="text-lg font-semibold">{title}</AlertDialog.Title>
      {#if description}<AlertDialog.Description class="mt-1 text-sm text-muted-foreground">{description}</AlertDialog.Description>{/if}
      {#if children}<div class="mt-3">{@render children()}</div>{/if}
      <div class="mt-5 flex justify-end gap-2">
        <AlertDialog.Cancel class="btn">{cancelLabel}</AlertDialog.Cancel>
        <AlertDialog.Action class={danger ? 'btn btn-danger' : 'btn btn-primary'} onclick={() => { onConfirm?.(); open = false; }}>{confirmLabel}</AlertDialog.Action>
      </div>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>
