<script lang="ts">
  import { X } from '@lucide/svelte';
  import type { HTMLInputAttributes } from 'svelte/elements';

  let {
    value = $bindable(''),
    clearLabel = 'Clear search',
    cell = false,
    class: extra = '',
    ...restProps
  }: HTMLInputAttributes & {
    clearLabel?: string;
    /** Adds the lab/bench touch-friendly .cell-input styling. */
    cell?: boolean;
  } = $props();

  let ref = $state<HTMLInputElement | null>(null);
</script>

<div class="relative flex items-center">
  <input
    bind:this={ref}
    bind:value
    class="input {cell ? 'cell-input' : ''} pr-8 {extra}"
    {...restProps}
  />
  {#if value}
    <button
      type="button"
      class="absolute right-1 flex h-7 w-7 items-center justify-center rounded-md text-muted-foreground hover:bg-surface2 hover:text-ink"
      aria-label={clearLabel}
      title={clearLabel}
      onclick={() => {
        value = '';
        ref?.focus();
      }}
    >
      <X size={14} aria-hidden="true" />
    </button>
  {/if}
</div>
