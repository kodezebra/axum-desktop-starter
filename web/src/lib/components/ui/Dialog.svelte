<script lang="ts">
  import { Dialog } from 'bits-ui';
  import { X } from '@lucide/svelte';
  import type { Snippet } from 'svelte';
  import AlertDialog from './AlertDialog.svelte';

  let {
    open = $bindable(false),
    title,
    description = '',
    placement = 'center',
    wide = false,
    dirty = false,
    onInteractOutside,
    onEscapeKeydown,
    footer,
    children,
  }: {
    open?: boolean;
    title: string;
    description?: string;
    /** 'right' = side drawer anchored to the right edge (master-detail). */
    placement?: 'center' | 'right';
    /** Wider centered surface (print previews, dense tables). */
    wide?: boolean;
    /** When true, X / overlay-click / Escape / footer Cancel ask before closing. */
    dirty?: boolean;
    /** Forwarded to bits-ui when not dirty; call event.preventDefault() to keep the dialog open. */
    onInteractOutside?: (event: Event) => void;
    onEscapeKeydown?: (event: Event) => void;
    /** Pinned action bar. Receives `requestClose`, which honours the dirty guard. */
    footer?: Snippet<[requestClose: () => void]>;
    children: Snippet;
  } = $props();

  let discardOpen = $state(false);

  function requestClose() {
    if (dirty) discardOpen = true;
    else open = false;
  }

  function handleInteractOutside(event: Event) {
    if (dirty) {
      event.preventDefault();
      discardOpen = true;
    } else {
      onInteractOutside?.(event);
    }
  }

  function handleOpenAutoFocus(event: Event) {
    // Land on the first field, not the Close button, so typing works immediately.
    const root = ((event.currentTarget ?? event.target) as HTMLElement | null)?.closest?.('[role="dialog"]')
      ?? document.querySelector('[role="dialog"]');
    const field = root?.querySelector<HTMLElement>('input:not([type="hidden"]), textarea, select');
    if (field) {
      event.preventDefault();
      field.focus();
    }
  }

  function handleEscapeKeydown(event: Event) {
    if (dirty) {
      event.preventDefault();
      discardOpen = true;
    } else {
      onEscapeKeydown?.(event);
    }
  }
</script>

<Dialog.Root bind:open>
  <Dialog.Portal>
    <Dialog.Overlay class="fixed inset-0 z-40 bg-black/50" />
    <Dialog.Content
      onOpenAutoFocus={handleOpenAutoFocus}
      onInteractOutside={handleInteractOutside}
      onEscapeKeydown={handleEscapeKeydown}
      class={placement === 'right'
        ? 'fixed inset-x-0 bottom-0 z-50 flex max-h-[88vh] flex-col rounded-t-xl border-t border-border bg-surface text-ink shadow-xl sm:top-0 sm:left-auto sm:h-full sm:max-h-none sm:w-[min(92vw,600px)] sm:rounded-none sm:border-t-0 sm:border-l'
        : wide
          ? 'fixed top-1/2 left-1/2 z-50 flex max-h-[92vh] w-[min(96vw,980px)] -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden rounded-xl border border-border bg-surface text-ink shadow-xl'
          : 'fixed top-1/2 left-1/2 z-50 flex max-h-[88vh] w-[min(92vw,580px)] -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden rounded-xl border border-border bg-surface text-ink shadow-xl'}
    >
      <div class="flex shrink-0 items-start gap-3 px-5 pt-5 pb-4">
        <div class="min-w-0 flex-1">
          <Dialog.Title class="text-lg font-semibold">{title}</Dialog.Title>
          <Dialog.Description class="sr-only">{description || title}</Dialog.Description>
        </div>
        <button type="button" class="btn px-2" aria-label="Close" onclick={requestClose}><X size={16} /></button>
      </div>
      <div class="min-h-0 flex-1 overflow-y-auto px-5 pb-5 @container">{@render children()}</div>
      {#if footer}
        <div class="shrink-0 border-t border-border bg-surface px-5 py-3">{@render footer(requestClose)}</div>
      {/if}
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>

<AlertDialog
  bind:open={discardOpen}
  title="Discard changes?"
  description="You have unsaved changes. Discard them and close?"
  confirmLabel="Discard changes"
  cancelLabel="Keep editing"
  danger
  onConfirm={() => {
    discardOpen = false;
    open = false;
  }}
/>
