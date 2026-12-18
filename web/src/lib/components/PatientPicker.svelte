<script lang="ts">
  import { listPatients, type Patient } from '../api';
  import Field from './ui/Field.svelte';
  import { TriangleAlert, X } from 'lucide-svelte';

  let {
    onselect,
    onclear,
    label = 'Patient',
  }: { onselect: (p: Patient) => void; onclear?: () => void; label?: string } = $props();

  let query = $state('');
  let results = $state<Patient[]>([]);
  let open = $state(false);
  let highlight = $state(0);
  let selected = $state<Patient | null>(null);
  let searchInput = $state<HTMLInputElement | null>(null);

  async function search() {
    try {
      results = await listPatients(query);
      highlight = 0;
      open = true;
    } catch {
      results = [];
    }
  }

  function choose(p: Patient) {
    selected = p;
    query = '';
    results = [];
    open = false;
    onselect(p);
  }

  function clear() {
    selected = null;
    query = '';
    results = [];
    open = false;
    onclear?.();
    searchInput?.focus();
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown' && results.length) {
      e.preventDefault();
      highlight = Math.min(highlight + 1, results.length - 1);
    } else if (e.key === 'ArrowUp' && results.length) {
      e.preventDefault();
      highlight = Math.max(highlight - 1, 0);
    } else if (e.key === 'Enter') {
      const pick = results[highlight];
      if (pick) {
        e.preventDefault();
        choose(pick);
      }
    } else if (e.key === 'Escape') {
      open = false;
    }
  }
</script>

<Field {label} class="relative">
  {#if selected}
    <div class="input flex items-center gap-2">
      <span class="min-w-0 truncate">
        <span class="font-semibold">{selected.patient_number}</span>
        <span class="muted"> · {selected.first_name} {selected.last_name} · {selected.sex}{#if selected.date_of_birth} · {selected.date_of_birth}{/if}</span>
      </span>
      {#if selected.allergies}
        <span class="flex shrink-0 items-center gap-1 rounded-full border border-danger px-1.5 py-0.5 text-[11px] font-semibold text-danger">
          <TriangleAlert size={11} aria-hidden="true" /> Allergy
        </span>
      {/if}
      <button type="button" class="btn ml-auto shrink-0 px-1.5" aria-label="Clear patient" onclick={clear}><X size={14} /></button>
    </div>
  {:else}
    <input
      bind:this={searchInput}
      class="input"
      placeholder="Search name or patient number…"
      aria-label={label}
      autocomplete="off"
      bind:value={query}
      oninput={search}
      onfocus={search}
      onkeydown={onKeydown}
    />
    {#if open && results.length}
      <div class="absolute top-full z-20 mt-1 max-h-64 w-full overflow-auto rounded-lg border border-border bg-surface shadow-lg" role="listbox" aria-label="Patient results">
        {#each results as p, i (p.id)}
          <button
            type="button"
            class="flex w-full items-center gap-2 px-3 py-2 text-left text-sm hover:opacity-90 {i === highlight ? 'bg-accent-soft' : ''}"
            onmouseenter={() => (highlight = i)}
            onclick={() => choose(p)}
          >
            <span class="min-w-0">
              <span class="font-semibold">{p.patient_number}</span>
              <span class="muted"> · {p.first_name} {p.middle_name ?? ''} {p.last_name} · {p.sex}{#if p.date_of_birth} · {p.date_of_birth}{/if}</span>
            </span>
            {#if p.allergies}
              <span class="ml-auto flex shrink-0 items-center gap-1 rounded-full border border-danger px-1.5 py-0.5 text-[11px] font-semibold text-danger">
                <TriangleAlert size={11} aria-hidden="true" /> Allergy
              </span>
            {/if}
          </button>
        {/each}
      </div>
    {/if}
  {/if}
</Field>
