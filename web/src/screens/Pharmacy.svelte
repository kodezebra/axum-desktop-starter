<script lang="ts">
  import {
    createMedicine,
    dispensePrescription,
    getPrescription,
    listMedicines,
    listPendingPrescriptions,
    receiveStock,
    setMedicinePrice,
    ugx,
    uuid,
    type MedicineStock,
    type PrescriptionView,
  } from '../lib/api';
  import { showToast, store } from '../lib/store.svelte';
  import Button from '../lib/components/ui/Button.svelte';
  import Field from '../lib/components/ui/Field.svelte';
  import { Plus, TriangleAlert } from 'lucide-svelte';
  import AlertDialog from '../lib/components/ui/AlertDialog.svelte';
  import DatePicker from '../lib/components/ui/DatePicker.svelte';
  import Select from '../lib/components/ui/Select.svelte';
  import Badge, { badgeVariant } from '../lib/components/ui/Badge.svelte';

  let medicines = $state<MedicineStock[]>([]);
  let pending = $state<PrescriptionView[]>([]);
  let selected = $state<PrescriptionView | null>(null);
  let med = $state({ code: '', name: '', generic_name: '', strength: '', dosage_form: '', unit: '', selling_price: '0' });
  let priceDrafts = $state<Record<string, string>>({});
  let savingPriceId = $state<string | null>(null);
  let stock = $state({ medicine_id: '', batch_number: '', expiry_date: '', purchase_price: '0', selling_price: '0', quantity: '1' });
  let showAddMed = $state(false);
  let savingStock = $state(false);
  let dispensing = $state(false);
  let dispenseQty = $state<Record<string, string>>({});
  let dispenseConfirmOpen = $state(false);
  let dispenseKey = $state('');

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
        selling_price: Number(med.selling_price),
      });
      showToast('Medicine added');
      med = { code: '', name: '', generic_name: '', strength: '', dosage_form: '', unit: '', selling_price: '0' };
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Save failed', 'err');
    }
  }

  async function saveMedicinePrice(m: MedicineStock) {
    const price = Number(priceDrafts[m.id] ?? m.selling_price);
    if (!Number.isFinite(price) || price < 0) return showToast('Price must be 0 or more', 'err');
    savingPriceId = m.id;
    try {
      await setMedicinePrice(m.id, price);
      const next = { ...priceDrafts };
      delete next[m.id];
      priceDrafts = next;
      showToast(`${m.name} price set to ${ugx(price)}`);
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Could not save price', 'err');
    } finally {
      savingPriceId = null;
    }
  }

  async function submitStock(ev: SubmitEvent) {
    ev.preventDefault();
    if (savingStock) return;
    savingStock = true;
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
      // Repeat-entry: keep medicine + prices for the next delivery-note line,
      // clear the per-line fields so the same line can't be received twice.
      stock = { ...stock, batch_number: '', expiry_date: '', quantity: '1' };
      await load();
      document.getElementById('ph-batch')?.focus();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Receive failed', 'err');
    } finally {
      savingStock = false;
    }
  }

  async function openRx(id: string) {
    try {
      selected = await getPrescription(id);
      dispenseQty = Object.fromEntries(
        selected.items.map((it) => [it.id, String(it.quantity - it.quantity_dispensed)]),
      );
      dispenseKey = uuid();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Load failed', 'err');
    }
  }

  async function dispense(id: string) {
    if (dispensing || !selected) return;
    const items: { prescription_item_id: string; quantity: number }[] = [];
    for (const it of selected.items) {
      const qty = Number(dispenseQty[it.id] ?? 0);
      const remaining = it.quantity - it.quantity_dispensed;
      if (!Number.isInteger(qty) || qty < 0 || qty > remaining) {
        return showToast(`Enter a quantity between 0 and ${remaining} for each item`, 'err');
      }
      if (qty > 0) items.push({ prescription_item_id: it.id, quantity: qty });
    }
    if (!items.length) return showToast('Enter a quantity to dispense', 'err');
    dispensing = true;
    try {
      await dispensePrescription(id, { items }, dispenseKey);
      showToast('Dispensed — stock deducted, invoice charge added');
      selected = null;
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'Dispense failed', 'err');
    } finally {
      dispensing = false;
    }
  }
</script>

<div class="grid gap-4 xl:grid-cols-2">
  <div class="space-y-4">
    <section class="card">
      <h3 class="mb-3 font-semibold">Medicines & stock</h3>
      <table class="tbl">
        <thead><tr><th>Code</th><th>Name</th><th>Price (UGX)</th><th>Stock</th><th>Nearest expiry</th></tr></thead>
        <tbody>
          {#each medicines as m (m.id)}
            {@const draft = priceDrafts[m.id]}
            <tr>
              <td>{m.code}</td><td>{m.name}</td>
              <td>
                <div class="flex items-center gap-1.5">
                  <input
                    class="input w-24"
                    type="number"
                    min="0"
                    step="1"
                    aria-label={`Selling price for ${m.name}`}
                    value={draft ?? String(m.selling_price)}
                    oninput={(e) => (priceDrafts = { ...priceDrafts, [m.id]: (e.currentTarget as HTMLInputElement).value })}
                  />
                  <Button
                    size="sm"
                    loading={savingPriceId === m.id}
                    disabled={draft === undefined || Number(draft) === m.selling_price}
                    onclick={() => saveMedicinePrice(m)}
                  >Save</Button>
                </div>
              </td>
              <td><Badge variant={m.quantity_remaining <= 10 ? 'bad' : 'neutral'}>{m.quantity_remaining}</Badge></td>
              <td>{m.nearest_expiry ?? '—'}</td>
            </tr>
          {/each}
          {#if !medicines.length}<tr><td colspan="5" class="muted">No medicines yet.</td></tr>{/if}
        </tbody>
      </table>
    </section>

    <section class="card">
      <div class="flex items-center gap-2">
        <h4 class="font-semibold">Add medicine</h4>
        <Button variant="ghost" size="sm" class="ml-auto" onclick={() => (showAddMed = !showAddMed)}>{showAddMed ? 'Hide' : 'Show form'}</Button>
      </div>
      {#if showAddMed}
      <form class="mt-3 grid grid-cols-2 gap-2" onsubmit={submitMedicine}>
        <Field label="Code" forId="ph-code" required><input id="ph-code" class="input" required bind:value={med.code} /></Field>
        <Field label="Name" forId="ph-name" required><input id="ph-name" class="input" required bind:value={med.name} /></Field>
        <Field label="Generic" forId="ph-generic"><input id="ph-generic" class="input" bind:value={med.generic_name} /></Field>
        <Field label="Strength" forId="ph-strength"><input id="ph-strength" class="input" bind:value={med.strength} /></Field>
        <Field label="Dosage form" forId="ph-dosage-form"><input id="ph-dosage-form" class="input" list="ph-dosage-form-list" bind:value={med.dosage_form} /></Field>
        <datalist id="ph-dosage-form-list">
          {#each ['Tablet', 'Capsule', 'Syrup', 'Injection', 'Cream', 'Drops'] as f (f)}<option value={f}></option>{/each}
        </datalist>
        <Field label="Unit" forId="ph-unit"><input id="ph-unit" class="input" list="ph-unit-list" bind:value={med.unit} placeholder="tablet" /></Field>
        <Field label="Selling price (UGX)" forId="ph-med-selling-price" hint="Default selling price — used to prefill Receive stock"><input id="ph-med-selling-price" class="input" type="number" min="0" step="1" bind:value={med.selling_price} /></Field>
        <datalist id="ph-unit-list">
          {#each ['tablet', 'capsule', 'bottle', 'vial', 'tube', 'sachet'] as u (u)}<option value={u}></option>{/each}
        </datalist>
        <div><Button variant="primary" type="submit"><Plus size={14} aria-hidden="true" /> Add medicine</Button></div>
      </form>
      {/if}
    </section>

    <section class="card">
      <h4 class="mb-2 font-semibold">Receive stock</h4>
      <form class="grid grid-cols-2 gap-2" onsubmit={submitStock}>
        <Field label="Medicine" required>
          <Select ariaLabel="Medicine" required allowEmpty bind:value={stock.medicine_id} onchange={(v) => { const m = medicines.find((x) => x.id === v); if (m) stock = { ...stock, selling_price: String(m.selling_price) }; }} options={[{ value: '', label: '— select —' }, ...medicines.map((m) => ({ value: m.id, label: `${m.name} · ${m.code}` }))]} />
        </Field>
        <Field label="Batch" forId="ph-batch" required><input id="ph-batch" class="input" required bind:value={stock.batch_number} /></Field>
        <Field label="Expiry" required><DatePicker bind:value={stock.expiry_date} label="Expiry date" /></Field>
        <Field label="Quantity" forId="ph-quantity" required><input id="ph-quantity" class="input" type="number" min="1" required bind:value={stock.quantity} /></Field>
        <Field label="Purchase UGX" forId="ph-purchase-ugx"><input id="ph-purchase-ugx" class="input" type="number" min="0" bind:value={stock.purchase_price} /></Field>
        <Field label="Selling UGX" forId="ph-selling-ugx" hint="Prefilled from the medicine price — this batch's price is what dispensing charges"><input id="ph-selling-ugx" class="input" type="number" min="0" bind:value={stock.selling_price} /></Field>
        <div><Button type="submit" loading={savingStock}>{savingStock ? 'Receiving…' : 'Receive'}</Button></div>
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
        <p class="font-semibold">{selected.prescription.prescription_number} — {selected.patient_number} {selected.patient_name}</p>
        {#if selected.allergies}
          <p class="mt-1 flex items-center gap-1 text-sm font-semibold text-danger"><TriangleAlert size={14} aria-hidden="true" /> Allergy: {selected.allergies} — check before dispensing</p>
        {/if}
        <table class="tbl mt-2">
          <thead><tr><th>Medicine</th><th>Dose</th><th>Qty</th><th>Dispensed</th><th>Dispense now</th></tr></thead>
          <tbody>
            {#each selected.items as it (it.id)}
              <tr>
                <td>{medicines.find((m) => m.id === it.medicine_id)?.name ?? 'Unknown medicine'}</td>
                <td>{it.dose} {it.route} {it.frequency}</td>
                <td>{it.quantity}</td><td>{it.quantity_dispensed}</td>
                <td>
                  <input
                    class="input w-20"
                    type="number"
                    min="0"
                    max={it.quantity - it.quantity_dispensed}
                    step="1"
                    aria-label={`Quantity to dispense for ${medicines.find((m) => m.id === it.medicine_id)?.name ?? 'medicine'}`}
                    value={dispenseQty[it.id] ?? String(it.quantity - it.quantity_dispensed)}
                    oninput={(e) => (dispenseQty = { ...dispenseQty, [it.id]: (e.currentTarget as HTMLInputElement).value })}
                  />
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
        <Button variant="primary" loading={dispensing} onclick={() => (dispenseConfirmOpen = true)} class="mt-3">
          Dispense selected (FEFO)
        </Button>
        <p class="muted mt-1 text-xs">Adjust quantities for partial dispensing (e.g. stock or affordability shortfalls) — the rest stays pending.</p>
        <p class="muted mt-1 text-xs">Selling prices are snapshotted onto the invoice at dispense time.</p>
      </div>
    {/if}
  </section>
</div>

{#if selected}
  <AlertDialog
    bind:open={dispenseConfirmOpen}
    title="Dispense this prescription?"
    description={`${selected.patient_number} ${selected.patient_name} — ${selected.prescription.prescription_number}. The entered quantities will be dispensed (FEFO), stock deducted, and the invoice charged.${selected.allergies ? ` Allergy on record: ${selected.allergies}.` : ''}`}
    confirmLabel="Dispense (FEFO)"
    onConfirm={() => dispense(selected!.prescription.id)}
  />
{/if}
