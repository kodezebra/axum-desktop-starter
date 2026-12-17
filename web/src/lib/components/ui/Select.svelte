<script lang="ts">
  import { Select } from 'bits-ui';
  import { Check, ChevronDown } from 'lucide-svelte';

  export interface Option {
    value: string;
    label: string;
  }

  let {
    options,
    value = $bindable(''),
    placeholder = '— select —',
    onchange,
    required = false,
    disabled = false,
    allowEmpty = false,
    class: triggerClass = '',
    ariaLabel,
  }: {
    options: Option[];
    value?: string;
    placeholder?: string;
    onchange?: (v: string) => void;
    required?: boolean;
    disabled?: boolean;
    /** Map the '' option to a sentinel (bits-ui forbids empty item values). */
    allowEmpty?: boolean;
    class?: string;
    ariaLabel?: string;
  } = $props();

  const EMPTY = '__empty__';
  const toBits = (v: string) => (allowEmpty && v === '' ? EMPTY : v);
  const fromBits = (v: string) => (allowEmpty && v === EMPTY ? '' : v);
</script>

<Select.Root
  type="single"
  value={toBits(value)}
  {required}
  {disabled}
  onValueChange={(v) => {
    value = fromBits(v);
    onchange?.(value);
  }}
>
  <Select.Trigger class="input flex items-center justify-between gap-2 text-left {triggerClass}" {disabled} aria-label={ariaLabel}>
    <Select.Value {placeholder} />
    <ChevronDown size={15} class="muted shrink-0" />
  </Select.Trigger>
  <Select.Portal>
    <Select.Content
      class="bits-select-content z-50 max-h-64 overflow-y-auto rounded-lg border shadow-xl bg-surface border-border text-ink"
    >
      <Select.Viewport>
        {#each options as opt (opt.value)}
          <Select.Item value={toBits(opt.value)} label={opt.label} class="bits-select-item flex cursor-pointer items-center gap-2 px-3 py-1.5 text-sm">
            {#snippet children({ selected })}
              <span class="w-4 shrink-0">{#if selected}<Check size={14} />{/if}</span>
              <span>{opt.label}</span>
            {/snippet}
          </Select.Item>
        {/each}
      </Select.Viewport>
    </Select.Content>
  </Select.Portal>
</Select.Root>
