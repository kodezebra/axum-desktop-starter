<script lang="ts">
  import { Switch } from 'bits-ui';

  let {
    checked = $bindable(false),
    onchange,
    label,
  }: {
    checked?: boolean;
    onchange?: (v: boolean) => void;
    label?: string;
  } = $props();
</script>

<Switch.Root
  bind:checked
  onCheckedChange={(v) => onchange?.(v)}
  aria-label={label}
  class="bits-switch inline-flex h-6 w-11 shrink-0 items-center rounded-full border border-border bg-surface-2 px-0.5 transition-colors"
>
  <Switch.Thumb class="bits-switch-thumb block h-5 w-5 rounded-full bg-surface shadow" />
</Switch.Root>
