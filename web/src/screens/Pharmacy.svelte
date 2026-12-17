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
          {#each medicines as m (m.medicine.id)}
            <tr>
              <td>{m.medicine.code}</td><td>{m.medicine.name}</td>
              <td><span class="badge" class:badge-bad={m.quantity_remaining <= 10}>{m.quantity_remaining}</span></td>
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
        <label class="field"><span class="label">Code *</span><input class="input" required bind:value={med.code} /></label>
        <label class="field"><span class="label">Name *</span><input class="input" required bind:value={med.name} /></label>
        <label class="field"><span class="label">Generic</span><input class="input" bind:value={med.generic_name} /></label>
        <label class="field"><span class="label">Strength</span><input class="input" bind:value={med.strength} /></label>
        <label class="field"><span class="label">Dosage form</span><input class="input" bind:value={med.dosage_form} /></label>
        <label class="field"><span class="label">Unit</span><input class="input" bind:value={med.unit} placeholder="tablet" /></label>
        <div><button class="btn btn-primary" type="submit">Add medicine</button></div>
      </form>
    </section>

    <section class="card">
      <h4 class="mb-2 font-semibold">Receive stock</h4>
      <form class="grid grid-cols-2 gap-2" onsubmit={submitStock}>
        <label class="field"><span class="label">Medicine</span>
          <select class="input" required bind:value={stock.medicine_id}>
            <option value="">— select —</option>
            {#each medicines as m (m.medicine.id)}<option value={m.medicine.id}>{m.medicine.name}</option>{/each}
          </select>
        </label>
        <label class="field"><span class="label">Batch *</span><input class="input" required bind:value={stock.batch_number} /></label>
        <label class="field"><span class="label">Expiry *</span><input class="input" type="date" required bind:value={stock.expiry_date} /></label>
        <label class="field"><span class="label">Quantity *</span><input class="input" type="number" min="1" required bind:value={stock.quantity} /></label>
        <label class="field"><span class="label">Purchase UGX</span><input class="input" type="number" min="0" bind:value={stock.purchase_price} /></label>
        <label class="field"><span class="label">Selling UGX</span><input class="input" type="number" min="0" bind:value={stock.selling_price} /></label>
        <div><button class="btn" type="submit">Receive</button></div>
      </form>
    </section>
  </div>

  <section class="card h-fit">
    <h3 class="mb-3 font-semibold">Pending prescriptions</h3>
    {#each pending as v (v.prescription.id)}
      <button class="mb-2 block w-full rounded-lg border px-3 py-2 text-left" style="border-color:var(--border)" onclick={() => openRx(v.prescription.id)}>
        <span class="font-semibold">{v.prescription.prescription_number}</span>
        <span class="muted">· {v.patient_number} {v.patient_name} · {v.encounter_number}</span>
        <span class="badge">{v.prescription.status}</span>
      </button>
    {/each}
    {#if !pending.length}<p class="muted">Nothing pending.</p>{/if}

    {#if selected}
      <div class="mt-3 border-t pt-3" style="border-color:var(--border)">
        <p class="font-semibold">{selected.prescription.prescription_number} — {selected.patient_name}</p>
        <table class="tbl mt-2">
          <thead><tr><th>Medicine</th><th>Dose</th><th>Qty</th><th>Dispensed</th></tr></thead>
          <tbody>
            {#each selected.items as it (it.id)}
              <tr>
                <td>{medicines.find((m) => m.medicine.id === it.medicine_id)?.medicine.name ?? it.medicine_id.slice(0, 8)}</td>
                <td>{it.dose} {it.route} {it.frequency}</td>
                <td>{it.quantity}</td><td>{it.quantity_dispensed}</td>
              </tr>
            {/each}
          </tbody>
        </table>
        <button class="btn btn-primary mt-3" onclick={() => dispense(selected!.prescription.id)}>
          Dispense remaining (FEFO)
        </button>
        <p class="muted mt-1 text-xs">Selling prices are snapshotted onto the invoice at dispense time.</p>
      </div>
    {/if}
  </section>
</div>
