<script lang="ts">
  import { Select } from 'bits-ui';
  import { Check, ChevronDown } from '@lucide/svelte';
  import { preferredSide } from '../../pickerUtils';

  export interface Option {
    value: string;
    label: string;
  }

  let {
    options,
    // No fallback on purpose: callers may bind possibly-undefined sources
    // (e.g. resultValues[t.id] for untouched lab tests); a $bindable('')
    // fallback makes Svelte throw props_invalid_value for those.
    value = $bindable(),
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
  // Render the label ourselves: bits' Select.Value falls back to the raw
  // sentinel value while the portal items are unmounted, leaking "__empty__".
  const resolved = $derived(value ?? '');
  const currentLabel = $derived(options.find((o) => o.value === resolved)?.label ?? placeholder);
  // Prefer opening below; flip above only when <160px remains below
  // (default flip compared against natural height and flipped too eagerly).
  let triggerEl = $state<HTMLButtonElement | null>(null);
  let popSide = $state<'bottom' | 'top'>('bottom');
</script>

<Select.Root
  type="single"
  value={toBits(resolved)}
  {required}
  {disabled}
  onValueChange={(v) => {
    const next = fromBits(v);
    value = next;
    onchange?.(next);
  }}
  onOpenChange={(o) => {
    if (o) popSide = preferredSide(triggerEl);
  }}
>
  <Select.Trigger bind:ref={triggerEl} class="input flex min-w-0 items-center justify-between gap-2 text-left {triggerClass}" {disabled} aria-label={ariaLabel} onclick={() => (popSide = preferredSide(triggerEl))}>
    <span class="min-w-0 truncate">{currentLabel}</span>
    <ChevronDown size={15} class="muted shrink-0" />
  </Select.Trigger>
  <Select.Portal>
    <Select.Content
      align="start"
      collisionPadding={8}
      side={popSide}
      avoidCollisions={false}
      class="bits-select-content z-50 max-h-[min(20rem,var(--bits-floating-available-height,20rem))] w-(--bits-select-anchor-width) max-w-[92vw] overflow-y-auto rounded-lg border shadow-xl bg-surface border-border text-ink"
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
