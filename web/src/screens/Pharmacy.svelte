<script lang="ts">
  import {
    createMedicine,
    dispensePrescription,
    getPrescription,
    listMedicines,
    listPendingPrescriptions,
    receiveStock,
    ugx,
    uuid,
    type MedicineStock,
    type PrescriptionView,
  } from '../lib/api';
  import { showToast, store } from '../lib/store.svelte';
  import Button from '../lib/components/ui/Button.svelte';
  import Field from '../lib/components/ui/Field.svelte';
  import { Plus } from 'lucide-svelte';
  import DatePicker from '../lib/components/ui/DatePicker.svelte';
  import Select from '../lib/components/ui/Select.svelte';
  import Badge, { badgeVariant } from '../lib/components/ui/Badge.svelte';

  let medicines = $state<MedicineStock[]>([]);
  let pending = $state<PrescriptionView[]>([]);
  let selected = $state<PrescriptionView | null>(null);
  let med = $state({ code: '', name: '', generic_name: '', strength: '', dosage_form: '', unit: '' });
  let stock = $state({ medicine_id: '', batch_number: '', expiry_date: '', purchase_price: '0', selling_price: '0', quantity: '1' });

  async function load() {
    try {
      [medicines, pending] = await Promise.all([listMedicines(false), listPendingPrescriptions()]);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Load failed', 'err');
    }
  }
  $effect(() => {
    void store.refreshTick;
    void load();
  });

  async function submitMedicine(ev: SubmitEvent) {
    ev.preventDefault();
    try {
      await createMedicine({
        code: med.code,
        name: med.name,
        generic_name: med.generic_name || null,
        strength: med.strength || null,
        dosage_form: med.dosage_form || null,
        unit: med.unit || null,
      });
      showToast('Medicine added');
      med = { code: '', name: '', generic_name: '', strength: '', dosage_form: '', unit: '' };
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Save failed', 'err');
    }
  }

  async function submitStock(ev: SubmitEvent) {
    ev.preventDefault();
    try {
      await receiveStock({
        medicine_id: stock.medicine_id,
        batch_number: stock.batch_number,
        expiry_date: stock.expiry_date,
        purchase_price: Number(stock.purchase_price),
        selling_price: Number(stock.selling_price),
        quantity: Number(stock.quantity),
      });
      showToast('Stock received');
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Receive failed', 'err');
    }
  }

  async function openRx(id: string) {
    try {
      selected = await getPrescription(id);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Load failed', 'err');
    }
  }

  async function dispense(id: string) {
    try {
      await dispensePrescription(id, {}, uuid());
      showToast('Dispensed — stock deducted, invoice charge added');
      selected = null;
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Dispense failed', 'err');
    }
  }
</script>

<div class="grid gap-4 xl:grid-cols-2">
  <div class="space-y-4">
    <section class="card">
      <h3 class="mb-3 font-semibold">Medicines & stock</h3>
      <table class="tbl">
        <thead><tr><th>Code</th><th>Name</th><th>Stock</th><th>Nearest expiry</th></tr></thead>
        <tbody>
          {#each medicines as m (m.id)}
            <tr>
              <td>{m.code}</td><td>{m.name}</td>
              <td><Badge variant={m.quantity_remaining <= 10 ? 'bad' : 'neutral'}>{m.quantity_remaining}</Badge></td>
              <td>{m.nearest_expiry ?? '—'}</td>
            </tr>
          {/each}
          {#if !medicines.length}<tr><td colspan="4" class="muted">No medicines yet.</td></tr>{/if}
        </tbody>
      </table>
    </section>

    <section class="card">
      <h4 class="mb-2 font-semibold">Add medicine</h4>
      <form class="grid grid-cols-2 gap-2" onsubmit={submitMedicine}>
        <Field label="Code" forId="ph-code" required><input id="ph-code" class="input" required bind:value={med.code} /></Field>
        <Field label="Name" forId="ph-name" required><input id="ph-name" class="input" required bind:value={med.name} /></Field>
        <Field label="Generic" forId="ph-generic"><input id="ph-generic" class="input" bind:value={med.generic_name} /></Field>
        <Field label="Strength" forId="ph-strength"><input id="ph-strength" class="input" bind:value={med.strength} /></Field>
        <Field label="Dosage form" forId="ph-dosage-form"><input id="ph-dosage-form" class="input" bind:value={med.dosage_form} /></Field>
        <Field label="Unit" forId="ph-unit"><input id="ph-unit" class="input" bind:value={med.unit} placeholder="tablet" /></Field>
        <div><Button variant="primary" type="submit"><Plus size={14} aria-hidden="true" /> Add medicine</Button></div>
      </form>
    </section>

    <section class="card">
      <h4 class="mb-2 font-semibold">Receive stock</h4>
      <form class="grid grid-cols-2 gap-2" onsubmit={submitStock}>
        <Field label="Medicine" required>
          <Select ariaLabel="Medicine" required allowEmpty bind:value={stock.medicine_id} options={[{ value: '', label: '— select —' }, ...medicines.map((m) => ({ value: m.id, label: m.name }))]} />
        </Field>
        <Field label="Batch" forId="ph-batch" required><input id="ph-batch" class="input" required bind:value={stock.batch_number} /></Field>
        <Field label="Expiry" required><DatePicker bind:value={stock.expiry_date} label="Expiry date" /></Field>
        <Field label="Quantity" forId="ph-quantity" required><input id="ph-quantity" class="input" type="number" min="1" required bind:value={stock.quantity} /></Field>
        <Field label="Purchase UGX" forId="ph-purchase-ugx"><input id="ph-purchase-ugx" class="input" type="number" min="0" bind:value={stock.purchase_price} /></Field>
        <Field label="Selling UGX" forId="ph-selling-ugx"><input id="ph-selling-ugx" class="input" type="number" min="0" bind:value={stock.selling_price} /></Field>
        <div><Button type="submit">Receive</Button></div>
      </form>
    </section>
  </div>

  <section class="card h-fit">
    <h3 class="mb-3 font-semibold">Pending prescriptions</h3>
    {#each pending as v (v.prescription.id)}
      <button class="mb-2 block w-full rounded-lg border px-3 py-2 text-left border-border" onclick={() => openRx(v.prescription.id)}>
        <span class="font-semibold">{v.prescription.prescription_number}</span>
        <span class="muted">· {v.patient_number} {v.patient_name} · {v.encounter_number}</span>
        <Badge variant={badgeVariant(v.prescription.status)}>{v.prescription.status}</Badge>
      </button>
    {/each}
    {#if !pending.length}<p class="muted">Nothing pending.</p>{/if}

    {#if selected}
      <div class="mt-3 border-t pt-3 border-border">
        <p class="font-semibold">{selected.prescription.prescription_number} — {selected.patient_name}</p>
        <table class="tbl mt-2">
          <thead><tr><th>Medicine</th><th>Dose</th><th>Qty</th><th>Dispensed</th></tr></thead>
          <tbody>
            {#each selected.items as it (it.id)}
              <tr>
                <td>{medicines.find((m) => m.id === it.medicine_id)?.name ?? it.medicine_id.slice(0, 8)}</td>
                <td>{it.dose} {it.route} {it.frequency}</td>
                <td>{it.quantity}</td><td>{it.quantity_dispensed}</td>
              </tr>
            {/each}
          </tbody>
        </table>
        <Button variant="primary" onclick={() => dispense(selected!.prescription.id)} class="mt-3">
          Dispense remaining (FEFO)
        </Button>
        <p class="muted mt-1 text-xs">Selling prices are snapshotted onto the invoice at dispense time.</p>
      </div>
    {/if}
  </section>
</div>
