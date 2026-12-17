<script lang="ts">
  import { Tooltip } from 'bits-ui';
  import type { Snippet } from 'svelte';

  let {
    text,
    children,
    triggerClass = 'btn px-2',
    label,
    side = 'top',
  }: {
    text: string;
    children: Snippet;
    triggerClass?: string;
    label?: string;
    side?: 'top' | 'bottom' | 'left' | 'right';
  } = $props();
</script>

<Tooltip.Root>
  <Tooltip.Trigger class={triggerClass} aria-label={label}>
    {@render children()}
  </Tooltip.Trigger>
  <Tooltip.Portal>
    <Tooltip.Content class="menu-content px-2 py-1 text-xs" {side} sideOffset={6}>
      {text}
    </Tooltip.Content>
  </Tooltip.Portal>
</Tooltip.Root>
