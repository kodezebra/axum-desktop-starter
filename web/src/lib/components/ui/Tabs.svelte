<script lang="ts">
  import { Tabs } from 'bits-ui';
  import type { Snippet } from 'svelte';

  let {
    tabs,
    value = $bindable(''),
    panels,
  }: {
    tabs: { value: string; label: string }[];
    value?: string;
    panels: Record<string, Snippet>;
  } = $props();
</script>

<Tabs.Root bind:value>
  <Tabs.List class="bits-tabs-list mb-4">
    {#each tabs as t (t.value)}
      <Tabs.Trigger value={t.value} class="bits-tabs-trigger">{t.label}</Tabs.Trigger>
    {/each}
  </Tabs.List>
  {#each tabs as t (t.value)}
    <Tabs.Content value={t.value}>{@render panels[t.value]()}</Tabs.Content>
  {/each}
</Tabs.Root>
