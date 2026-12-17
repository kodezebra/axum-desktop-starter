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
  class="bits-switch inline-flex h-6 w-11 shrink-0 items-center rounded-full border px-0.5 transition-colors"
  style="border-color:var(--border);background:var(--surface2)"
>
  <Switch.Thumb class="bits-switch-thumb block h-5 w-5 rounded-full bg-white shadow" style="background:var(--surface)" />
</Switch.Root>
