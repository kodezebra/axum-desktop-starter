<script lang="ts">
  import { DropdownMenu } from 'bits-ui';
  import type { Snippet } from 'svelte';

  let {
    trigger,
    children,
    triggerClass = 'btn px-2',
    triggerLabel,
    triggerTitle,
    triggerDisabled = false,
    contentClass = 'w-56',
    align = 'end',
  }: {
    trigger: Snippet;
    children: Snippet;
    triggerClass?: string;
    triggerLabel?: string;
    triggerTitle?: string;
    triggerDisabled?: boolean;
    contentClass?: string;
    align?: 'start' | 'center' | 'end';
  } = $props();
</script>

<DropdownMenu.Root>
  <DropdownMenu.Trigger class={triggerClass} disabled={triggerDisabled} aria-label={triggerLabel || undefined} title={triggerTitle || undefined}>
    {@render trigger()}
  </DropdownMenu.Trigger>
  <DropdownMenu.Portal>
    <DropdownMenu.Content class="menu-content {contentClass}" {align} sideOffset={8}>
      {@render children()}
    </DropdownMenu.Content>
  </DropdownMenu.Portal>
</DropdownMenu.Root>
