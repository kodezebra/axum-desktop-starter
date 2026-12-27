<script lang="ts">
  import { fmtDate, patientEncounters, type Encounter } from '../api';
  import Field from './ui/Field.svelte';
  import CommandPicker, { type CommandOption } from './CommandPicker.svelte';
  import { store } from '../store.svelte';
  import { createQuery } from '@tanstack/svelte-query';

  let { onchange }: { onchange?: (id: string) => void } = $props();

  const pid = $derived(store.patient?.id ?? '');
  const encountersQuery = createQuery(() => ({
    queryKey: ['patient-encounters', pid],
    queryFn: () => patientEncounters(pid),
    enabled: !!pid,
  }));
  const encounters = $derived(encountersQuery.data ?? []);

  // Auto-select the OPEN encounter once per patient, when arriving
  // with no encounter chosen. Closed encounters are never seeded —
  // they are picked deliberately. SSE refetches of the same patient's
  // list must not override a later manual/cleared choice.
  let seededFor = '';
  $effect(() => {
    const list = encountersQuery.data;
    if (!list || !pid || seededFor === pid) return;
    seededFor = pid;
    if (!store.encounterId) {
      const open = list.find((e) => e.status === 'IN_PROGRESS');
      if (open) store.encounterId = open.id;
    }
  });

  // In-progress first, then newest — the one you almost always want is on top.
  const sorted = $derived(
    [...encounters].sort((a, b) => {
      const rank = (e: Encounter) => (e.status === 'IN_PROGRESS' ? 0 : 1);
      return rank(a) - rank(b) || b.created_at.localeCompare(a.created_at);
    }),
  );
  const shortStatus = (s: string) => (s === 'IN_PROGRESS' ? 'Open' : s === 'CLOSED' ? 'Closed' : s);
  // Human-readable primary label: the VS-… number is a date+serial code, not a name.
  const encLabel = (e: Encounter) => `${fmtDate(e.started_at)} · ${shortStatus(e.status)}`;
  const options = $derived<CommandOption[]>(
    sorted.map((e) => ({
      id: e.id,
      label: encLabel(e),
      detail: `${shortStatus(e.status)} · ${e.encounter_type}`,
      keywords: [e.encounter_number, fmtDate(e.started_at), e.status, e.encounter_type],
      group: e.status === 'IN_PROGRESS' ? 'Open encounters' : 'Closed encounters',
      status: e.status,
    })),
  );

  function choose(option: CommandOption) {
    store.encounterId = option.id;
    onchange?.(option.id);
  }
</script>

{#snippet encExtra({ option }: { option: CommandOption })}
  {#if option.status === 'IN_PROGRESS'}
    <span class="ml-auto shrink-0 rounded-full border border-success px-1.5 py-0.5 text-[11px] font-semibold text-success">Open</span>
  {/if}
{/snippet}

<Field label="Encounter" class="relative">
  <CommandPicker
    {options}
    bind:value={store.encounterId}
    selectedDisplay="input"
    placeholder="Search encounters…"
    ariaLabel="Encounter"
    emptyText="No encounters match your search."
    onSelectOption={choose}
    itemExtra={encExtra}
  />
</Field>
