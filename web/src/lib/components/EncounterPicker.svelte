<script lang="ts">
  import { patientEncounters, type Encounter } from '../api';
  import Field from './ui/Field.svelte';
  import { store } from '../store.svelte';
  import Select from './ui/Select.svelte';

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

<Field label="Encounter">
  <Select ariaLabel="Encounter"
    allowEmpty
    placeholder="— select encounter —"
    value={store.encounterId}
    options={[{ value: '', label: '— select encounter —' }, ...encounters.map((enc) => ({ value: enc.id, label: `${enc.encounter_number} · ${enc.status} · ${enc.encounter_type}` }))]}
    onchange={(v) => {
      store.encounterId = v;
      onchange?.(v);
    }}
  />
</Field>
