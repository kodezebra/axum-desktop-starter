<script lang="ts">
  import { fmtDate, patientEncounters, type Encounter } from '../api';
  import Field from './ui/Field.svelte';
  import { store } from '../store.svelte';

  let { onchange }: { onchange?: (id: string) => void } = $props();

  let encounters = $state<Encounter[]>([]);
  let query = $state('');
  let open = $state(false);
  let highlight = $state(0);
  let lastPid = '';
  let inputEl = $state<HTMLInputElement | null>(null);

  $effect(() => {
    const pid = store.patient?.id;
    if (!pid) {
      encounters = [];
      return;
    }
    void store.refreshTick;
    if (pid !== lastPid) {
      lastPid = pid;
      query = '';
      open = false;
    }
    patientEncounters(pid)
      .then((list) => {
        encounters = list;
        if (!store.encounterId && list.length) {
          store.encounterId = list.find((e) => e.status === 'IN_PROGRESS')?.id ?? list[0].id;
        }
      })
      .catch(() => (encounters = []));
  });

  // In-progress first, then newest — the one you almost always want is on top.
  const sorted = $derived(
    [...encounters].sort((a, b) => {
      const rank = (e: Encounter) => (e.status === 'IN_PROGRESS' ? 0 : 1);
      return rank(a) - rank(b) || b.created_at.localeCompare(a.created_at);
    }),
  );
  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const pool = q
      ? sorted.filter((e) =>
          `${fmtDate(e.started_at)} ${e.encounter_number} ${e.status} ${e.encounter_type}`.toLowerCase().includes(q),
        )
      : sorted;
    return pool.slice(0, 8);
  });
  const selected = $derived(encounters.find((e) => e.id === store.encounterId));
  const shortStatus = (s: string) => (s === 'IN_PROGRESS' ? 'Open' : s === 'CLOSED' ? 'Closed' : s);
  // Human-readable primary label: the VS-… number is a date+serial code, not a name.
  const encLabel = (e: Encounter) => `${fmtDate(e.started_at)} · ${shortStatus(e.status)}`;
  const displayValue = $derived(open ? query : selected ? encLabel(selected) : '');

  function choose(enc: Encounter) {
    store.encounterId = enc.id;
    onchange?.(enc.id);
    query = '';
    open = false;
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown' && filtered.length) {
      e.preventDefault();
      highlight = Math.min(highlight + 1, filtered.length - 1);
    } else if (e.key === 'ArrowUp' && filtered.length) {
      e.preventDefault();
      highlight = Math.max(highlight - 1, 0);
    } else if (e.key === 'Enter') {
      const pick = filtered[highlight];
      if (pick) {
        e.preventDefault();
        choose(pick);
      }
    } else if (e.key === 'Escape') {
      open = false;
      query = '';
    }
  }
</script>

<Field label="Encounter" class="relative">
  <input
    bind:this={inputEl}
    class="input"
    placeholder="Search encounters…"
    aria-label="Encounter"
    autocomplete="off"
    value={displayValue}
    onblur={() =>
      setTimeout(() => {
        if (document.activeElement !== inputEl) {
          open = false;
          query = '';
        }
      }, 100)}
    oninput={(e) => {
      query = (e.currentTarget as HTMLInputElement).value;
      highlight = 0;
      open = true;
    }}
    onfocus={() => (open = true)}
    onkeydown={onKeydown}
  />
  {#if open && filtered.length}
    <div class="absolute top-full z-20 mt-1 max-h-56 w-full overflow-auto rounded-lg border border-border bg-surface shadow-lg" role="listbox" aria-label="Encounters">
      {#each filtered as enc, i (enc.id)}
        <button
          type="button"
          class="flex w-full items-center gap-2 px-3 py-1.5 text-left text-sm hover:opacity-90 {i === highlight ? 'bg-accent-soft' : ''}"
          onmouseenter={() => (highlight = i)}
          onmousedown={(e) => {
            e.preventDefault();
            choose(enc);
          }}
        >
          <span class="min-w-0 truncate">
            <span class="font-medium">{fmtDate(enc.started_at)}</span>
            <span class="muted"> · {enc.encounter_number} · {enc.status} · {enc.encounter_type}</span>
          </span>
          {#if enc.status === 'IN_PROGRESS'}
            <span class="ml-auto shrink-0 rounded-full border border-success px-1.5 py-0.5 text-[11px] font-semibold text-success">Open</span>
          {/if}
        </button>
      {/each}
    </div>
  {/if}
</Field>
