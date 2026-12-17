<script lang="ts">
  import { patientEncounters, type Encounter } from '../api';
  import { store } from '../store.svelte';

  let { onchange }: { onchange?: (id: string) => void } = $props();
  let encounters = $state<Encounter[]>([]);

  $effect(() => {
    const pid = store.patient?.id;
    if (!pid) {
      encounters = [];
      return;
    }
    void store.refreshTick;
    patientEncounters(pid)
      .then((list) => {
        encounters = list;
        if (!store.encounterId && list.length) {
          store.encounterId = list.find((e) => e.status === 'IN_PROGRESS')?.id ?? list[0].id;
        }
      })
      .catch(() => (encounters = []));
  });
</script>

<div class="field">
  <span class="label">Encounter</span>
  <select
    class="input"
    value={store.encounterId}
    onchange={(e) => {
      store.encounterId = (e.target as HTMLSelectElement).value;
      onchange?.(store.encounterId);
    }}
  >
    <option value="">— select encounter —</option>
    {#each encounters as enc (enc.id)}
      <option value={enc.id}>{enc.encounter_number} · {enc.status} · {enc.encounter_type}</option>
    {/each}
  </select>
</div>
