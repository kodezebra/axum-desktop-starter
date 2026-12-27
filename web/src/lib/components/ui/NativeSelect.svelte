<script lang="ts">
  import { ChevronDown } from '@lucide/svelte';

  let {
    options,
    value = '',
    onchange,
    placeholder,
    disabled = false,
    ariaLabel,
  }: {
    options: { value: string; label: string }[];
    value?: string;
    onchange?: (v: string) => void;
    placeholder?: string;
    disabled?: boolean;
    ariaLabel?: string;
  } = $props();
</script>

<!-- Plain styled <select> for short fixed lists inside popovers/grids where a
     bits-ui Select portal would be nested-layer fragile (time, jump-to-month). -->
<div class="relative w-full">
  <select
    class="input appearance-none pr-8"
    {disabled}
    aria-label={ariaLabel}
    {value}
    onchange={(e) => onchange?.((e.currentTarget as HTMLSelectElement).value)}
  >
    {#if placeholder}<option value="" disabled>{placeholder}</option>{/if}
    {#each options as opt (opt.value)}
      <option value={opt.value}>{opt.label}</option>
    {/each}
  </select>
  <ChevronDown size={15} class="muted pointer-events-none absolute top-1/2 right-2.5 -translate-y-1/2" aria-hidden="true" />
</div>
