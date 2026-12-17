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
  }: {
    options: Option[];
    value?: string;
    placeholder?: string;
    onchange?: (v: string) => void;
  } = $props();
</script>

<Select.Root
  type="single"
  bind:value
  onValueChange={(v) => onchange?.(v)}
>
  <Select.Trigger class="input flex items-center justify-between gap-2 text-left">
    <Select.Value {placeholder} />
    <ChevronDown size={15} class="muted shrink-0" />
  </Select.Trigger>
  <Select.Portal>
    <Select.Content
      class="bits-select-content z-50 max-h-64 overflow-y-auto rounded-lg border shadow-xl"
      style="background:var(--surface);border-color:var(--border);color:var(--ink)"
    >
      <Select.Viewport>
        {#each options as opt (opt.value)}
          <Select.Item value={opt.value} label={opt.label} class="bits-select-item flex cursor-pointer items-center gap-2 px-3 py-1.5 text-sm">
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
