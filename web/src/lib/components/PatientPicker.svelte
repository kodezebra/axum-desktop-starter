<script lang="ts">
  import { listPatients, type Patient } from '../api';

  let {
    onselect,
    label = 'Patient',
  }: { onselect: (p: Patient) => void; label?: string } = $props();

  let query = $state('');
  let results = $state<Patient[]>([]);
  let open = $state(false);

  async function search() {
    try {
      results = await listPatients(query);
      open = true;
    } catch {
      results = [];
    }
  }
</script>

<div class="field relative">
  <span class="label">{label}</span>
  <input
    class="input"
    placeholder="Search name or patient number…"
    bind:value={query}
    oninput={search}
    onfocus={search}
  />
  {#if open && results.length}
    <div
      class="absolute z-20 mt-1 max-h-56 w-full overflow-auto rounded-lg border shadow-lg"
      style="background:var(--surface);border-color:var(--border);top:100%"
    >
      {#each results as p (p.id)}
        <button
          class="block w-full px-3 py-2 text-left hover:opacity-80"
          onclick={() => {
            open = false;
            query = `${p.patient_number} — ${p.first_name} ${p.last_name}`;
            onselect(p);
          }}
        >
          <span class="font-semibold">{p.patient_number}</span>
          <span class="muted"> · {p.first_name} {p.last_name} · {p.sex}</span>
        </button>
      {/each}
    </div>
  {/if}
</div>
