<script lang="ts">
  import { Checkbox } from 'bits-ui';
  import { Check } from '@lucide/svelte';

  let {
    checked = $bindable(false),
    onchange,
    label,
    disabled = false,
  }: {
    checked?: boolean;
    onchange?: (v: boolean) => void;
    label?: string;
    disabled?: boolean;
  } = $props();
</script>

<Checkbox.Root
  bind:checked
  onCheckedChange={(v) => onchange?.(v)}
  {disabled}
  aria-label={label}
  class="inline-flex h-4 w-4 shrink-0 items-center justify-center rounded border border-border-strong bg-surface text-transparent data-[state=checked]:border-accent data-[state=checked]:bg-primary data-[state=checked]:text-accent-ink disabled:opacity-50"
>
  {#if checked}<Check size={12} strokeWidth={3} aria-hidden="true" />{/if}
</Checkbox.Root>
