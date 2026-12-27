<script lang="ts">
  import { Popover } from 'bits-ui';
  import type { Snippet } from 'svelte';

  /**
   * Human name first; the long business number lives in a popover
   * (hover/focus/click) instead of shouting from every list row.
   * Search still matches the number — this only changes display.
   */
  let {
    name,
    id,
    facts = [],
    children,
  }: {
    name: string;
    /** Long business number shown at the top of the popover. */
    id: string;
    /** Extra popover lines (sex/DOB/phone/allergy…); empties dropped. */
    facts?: (string | null | undefined)[];
    children?: Snippet;
  } = $props();

  const lines = $derived(facts.filter((f): f is string => Boolean(f)));
</script>

<Popover.Root>
  <Popover.Trigger
    class="cursor-pointer text-left font-semibold underline decoration-dotted underline-offset-4 hover:decoration-solid"
    aria-label={`${name}, ${id}`}
  >
    {name}
  </Popover.Trigger>
  <Popover.Portal>
    <Popover.Content class="w-64 rounded-md border bg-popover p-3 text-popover-foreground shadow-md outline-none" align="start" sideOffset={6} collisionPadding={12}>
      <p class="font-mono text-xs text-muted-foreground">{id}</p>
      {#if lines.length}
        <ul class="mt-1.5 space-y-0.5 text-sm">
          {#each lines as line (line)}
            <li>{line}</li>
          {/each}
        </ul>
      {/if}
      {@render children?.()}
    </Popover.Content>
  </Popover.Portal>
</Popover.Root>
