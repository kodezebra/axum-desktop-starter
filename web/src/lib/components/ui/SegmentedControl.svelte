<script lang="ts">
  import type { Activity } from '@lucide/svelte';

  export interface SegmentOption {
    value: string;
    label: string;
    icon?: typeof Activity;
    swatch?: string;
  }

  let {
    options,
    value = $bindable(''),
    onchange,
    size = 'md',
    ariaLabel,
  }: {
    options: SegmentOption[];
    value?: string;
    onchange?: (v: string) => void;
    size?: 'sm' | 'md';
    ariaLabel?: string;
  } = $props();
</script>

<div class="flex flex-wrap gap-2" role="group" aria-label={ariaLabel}>
  {#each options as opt (opt.value)}
    {@const Icon = opt.icon}
    <button
      type="button"
      class="btn {size === 'sm' ? 'btn-sm' : ''}"
      class:btn-primary={value === opt.value}
      aria-pressed={value === opt.value}
      onclick={() => { value = opt.value; onchange?.(opt.value); }}
    >
      {#if opt.swatch}<span class="inline-block h-3 w-3 rounded-full border border-border-strong" style="background:{opt.swatch}" aria-hidden="true"></span>{/if}
      {#if Icon}<Icon size={15} aria-hidden="true" />{/if}
      {opt.label}
    </button>
  {/each}
</div>
