// Pharmacy catalogue, stock, prescribing and dispensing.

import { enc, request, V1 } from './core';

export interface Medicine {
  id: string;
  code: string;
  name: string;
  generic_name: string | null;
  strength: string | null;
  dosage_form: string | null;
  unit: string;
  selling_price: number;
  is_active: boolean;
  created_at: string;
  drug_product_id?: string | null;
  strength_mg?: number | null;
  aliases?: string | null;
  /** Stock of this medicine must carry an expiry date at receipt. */
  track_expiry: boolean;
}

export interface DoseSuggestion {
  ingredient: string;
  indication: string;
  dose_mg: number;
  units_per_dose: number | null;
  unit_label: string;
  dose_text: string;
  frequency: string;
  route: string;
  duration_text: string;
  quantity: number | null;
  instructions: string;
  warnings: string[];
  calculation: string;
  source: string;
  aware_class: string;
  /** Structured fields the prescription composer can submit as-is. */
  dose_amount: number | null;
  dose_unit: string | null;
  interval_hours: number | null;
  max_single_dose_mg: number | null;
  max_daily_dose_mg: number | null;
  prn: boolean;
}

// Server flattens `medicine` (#[serde(flatten)]): fields at top level.
export interface MedicineStock extends Medicine {
  quantity_remaining: number;
  nearest_expiry: string | null;
  last_purchase_price: number | null;
  undated_quantity: number;
}

export interface DrugReferenceHit {
  id: string;
  brand: string;
  dosage_form: string;
  generic_name: string;
  strength: string;
  composition_text: string;
}

export interface StockBatch {
  id: string;
  medicine_id: string;
  batch_number: string;
  expiry_date: string | null;
  purchase_price: number;
  selling_price: number;
  quantity_received: number;
  quantity_remaining: number;
  created_at: string;
  receipt_id: string | null;
}

export interface StockReceipt {
  id: string;
  number: string;
  reference: string | null;
  supplier: string | null;
  created_at: string;
}

export interface StockReceiptView {
  receipt: StockReceipt;
  batches: StockBatch[];
}

export interface ReceiveStockLine {
  medicine_id: string;
  batch_number: string;
  auto_batch_number: boolean;
  expiry_date: string | null;
  no_expiry_on_pack?: boolean;
  purchase_price: number;
  selling_price: number;
  quantity: number;
}

export interface Prescription {
  id: string;
  prescription_number: string;
  encounter_id: string;
  patient_id: string;
  prescribed_by: string | null;
  status: string;
  created_at: string;
}

export interface PrescriptionItem {
  id: string;
  prescription_id: string;
  medicine_id: string;
  dose: string;
  route: string;
  frequency: string;
  duration: string;
  quantity: number;
  instructions: string | null;
  quantity_dispensed: number;
  // Frozen medicine identity + structured dosing (server snapshots).
  medicine_name_snapshot?: string | null;
  medicine_code_snapshot?: string | null;
  medicine_strength_snapshot?: string | null;
  medicine_form_snapshot?: string | null;
  medicine_generic_snapshot?: string | null;
  dose_amount?: number | null;
  dose_unit?: string | null;
  frequency_code?: string | null;
  interval_hours?: number | null;
  duration_days?: number | null;
  route_code?: string | null;
  prn?: boolean;
  max_single_dose_mg?: number | null;
  max_daily_dose_mg?: number | null;
  dose_template_id?: string | null;
  dose_calculation?: string | null;
  dose_warnings?: string[];
  override_reason?: string | null;
}

export interface PrescriptionView {
  prescription: Prescription;
  prescribed_by_name: string | null;
  patient_number: string;
  patient_name: string;
  allergies: string | null;
  encounter_number: string;
  items: PrescriptionItem[];
  invoice_status: string | null;
  invoice_balance: number | null;
  has_billing_account: boolean;
}

// ---- pharmacy ----
export const listMedicines = (activeOnly = false, q = '', limit?: number, pricedOnly = false) => {
  const params = new URLSearchParams({ active: activeOnly ? 'true' : 'false' });
  if (q) params.set('q', q);
  if (limit != null) params.set('limit', String(limit));
  if (pricedOnly) params.set('priced', 'true');
  return request<MedicineStock[]>(`${V1}/medicines?${params.toString()}`);
};
export const searchDrugReference = (q = '') =>
  request<DrugReferenceHit[]>(`${V1}/drugs/reference${q ? `?q=${encodeURIComponent(q)}` : ''}`);
export const suggestDose = (p: {
  medicineId: string;
  weightKg?: number | null;
  ageMonths?: number | null;
  icd10?: string[];
}) => {
  const params = new URLSearchParams({ medicine_id: p.medicineId });
  if (p.weightKg != null) params.set('weight_kg', String(p.weightKg));
  if (p.ageMonths != null) params.set('age_months', String(p.ageMonths));
  if (p.icd10?.length) params.set('icd10', p.icd10.join(','));
  return request<DoseSuggestion | null>(`${V1}/drugs/suggest?${params.toString()}`);
};
export const createMedicine = (input: Record<string, unknown>) =>
  request<Medicine>(`${V1}/medicines`, {
    method: 'POST',
    body: JSON.stringify(input),
  });
export const updateMedicine = (id: string, input: Record<string, unknown>) =>
  request<Medicine>(`${V1}/medicines/${enc(id)}`, {
    method: 'PUT',
    body: JSON.stringify(input),
  });
export const archiveMedicine = (id: string) =>
  request<Medicine>(`${V1}/medicines/${enc(id)}/archive`, { method: 'POST', body: JSON.stringify({}) });
export const restoreMedicine = (id: string) =>
  request<Medicine>(`${V1}/medicines/${enc(id)}/restore`, { method: 'POST', body: JSON.stringify({}) });
export const setMedicinePrice = (id: string, priceUgx: number) =>
  request<Medicine>(`${V1}/medicines/${enc(id)}/price`, {
    method: 'PUT',
    body: JSON.stringify({ price_ugx: priceUgx }),
  });
export const receiveStock = (input: Record<string, unknown>) =>
  request<StockBatch>(`${V1}/stock-batches`, {
    method: 'POST',
    body: JSON.stringify(input),
  });
export const nextBatchNumber = () => request<{ batch_number: string }>(`${V1}/stock-batches/next-number`);
export const receiveStockBulk = (input: { reference?: string | null; supplier?: string | null; lines: ReceiveStockLine[] }, idempotencyKey: string) =>
  request<StockReceiptView>(`${V1}/stock-receipts`, {
    method: 'POST',
    headers: { 'idempotency-key': idempotencyKey },
    body: JSON.stringify(input),
  });
export const createPrescription = (encounterId: string, input: Record<string, unknown>) =>
  request<Prescription>(`${V1}/encounters/${enc(encounterId)}/prescriptions`, {
    method: 'POST',
    body: JSON.stringify(input),
  });
export const listPendingPrescriptions = () =>
  request<PrescriptionView[]>(`${V1}/prescriptions`);
export const getPrescription = (id: string) =>
  request<PrescriptionView>(`${V1}/prescriptions/${enc(id)}`);
export const dispensePrescription = (
  id: string,
  input?: Record<string, unknown>,
  idempotencyKey?: string,
) =>
  request<{ record: unknown; prescription: Prescription }>(
    `${V1}/prescriptions/${enc(id)}/dispense`,
    {
      method: 'POST',
      headers: idempotencyKey ? { 'idempotency-key': idempotencyKey } : {},
      body: JSON.stringify(input ?? {}),
    },
  );
