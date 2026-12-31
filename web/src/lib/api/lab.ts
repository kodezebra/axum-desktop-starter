// Laboratory catalogue, orders, samples and results.

import { enc, request, V1 } from './core';

export interface LabTest {
  id: string;
  local_code: string;
  display_name: string;
  synonyms: string | null;
  category: string;
  specimen_type: string;
  tube_type: string | null;
  loinc_code: string | null;
  value_type: string;
  unit: string | null;
  ref_low: number | null;
  ref_high: number | null;
  ref_text: string | null;
  critical_low: number | null;
  critical_high: number | null;
  allowed_values: string[];
  normal_values: string[];
  plain_explanation: string | null;
  quick_comments: string[];
  price_ugx: number;
  is_panel: boolean;
  is_component_only?: boolean;
  is_active: boolean;
  is_seeded: boolean;
  created_at: string;
}

// Server flattens `test` (#[serde(flatten)]): fields at top level.
export interface LabTestDetail extends LabTest {
  components: LabTest[];
}

export interface LabOrder {
  id: string;
  order_number: string;
  patient_id: string;
  encounter_id: string | null;
  ordered_by: string | null;
  reason: string | null;
  priority: string;
  status: string;
  comment: string | null;
  critical_notified_to: string | null;
  critical_notified_at: string | null;
  verified_by: string | null;
  verified_at: string | null;
  charged_at: string | null;
  created_at: string;
}

export interface LabSample {
  id: string;
  accession_number: string;
  order_id: string;
  specimen_type: string;
  tube_type: string | null;
  collected_at: string | null;
  received_at: string | null;
  condition: string;
  status: string;
  received_by: string | null;
  created_at: string;
}

export interface LabResult {
  id: string;
  order_id: string;
  order_item_id: string;
  patient_id: string;
  component_test_id: string;
  sample_id: string | null;
  display_name_snapshot: string;
  value_numeric: number | null;
  value_text: string | null;
  value_code: string | null;
  unit_snapshot: string | null;
  ref_low_snapshot: number | null;
  ref_high_snapshot: number | null;
  ref_text_snapshot: string | null;
  flag: string;
  flag_label: string;
  status: string;
  entered_by: string | null;
  verified_by: string | null;
  verified_at: string | null;
  supersedes_id: string | null;
  amendment_reason: string | null;
  created_at: string;
  updated_at: string;
}

export interface LabOrderItem {
  id: string;
  order_id: string;
  test_id: string;
  display_name_snapshot: string;
  local_code_snapshot: string;
  category_snapshot: string | null;
  specimen_type_snapshot: string | null;
  tube_type_snapshot: string | null;
  price_snapshot: number;
  sort_order: number;
}

/** Lite worklist row (list endpoint); full detail is LabOrderView. */
export interface LabOrderSummary {
  order: LabOrder;
  patient_number: string;
  patient_name: string;
  encounter_number: string | null;
  item_count: number;
  sample_count: number;
  result_count: number;
  invoice_status: string | null;
  invoice_balance: number | null;
  has_billing_account: boolean;
}

export interface LabOrderView {
  order: LabOrder;
  verified_by_name: string | null;
  patient_number: string;
  patient_name: string;
  encounter_number: string | null;
  items: LabOrderItem[];
  samples: LabSample[];
  tests: LabTest[];
  results: LabResult[];
}

// ---- laboratory ----
export const listLabTests = (q = '', active = '', limit?: number, pricedOnly = false) => {
  const params = new URLSearchParams();
  if (q) params.set('q', q);
  if (active) params.set('active', active);
  if (limit != null) params.set('limit', String(limit));
  if (pricedOnly) params.set('priced', 'true');
  const qs = params.toString();
  return request<LabTest[]>(`${V1}/lab-tests${qs ? `?${qs}` : ''}`);
};
export const getLabTest = (id: string) => request<LabTestDetail>(`${V1}/lab-tests/${enc(id)}`);
export const createLabTest = (input: Record<string, unknown>) =>
  request<LabTestDetail>(`${V1}/lab-tests`, {
    method: 'POST',
    body: JSON.stringify(input),
  });
export const archiveLabTest = (id: string) =>
  request<LabTestDetail>(`${V1}/lab-tests/${enc(id)}/archive`, { method: 'POST', body: JSON.stringify({}) });
export const restoreLabTest = (id: string) =>
  request<LabTestDetail>(`${V1}/lab-tests/${enc(id)}/restore`, { method: 'POST', body: JSON.stringify({}) });
export const setLabTestPrice = (id: string, priceUgx: number) =>
  request<LabTestDetail>(`${V1}/lab-tests/${enc(id)}/price`, {
    method: 'PUT',
    body: JSON.stringify({ price_ugx: priceUgx }),
  });
export const updateLabTest = (id: string, input: Record<string, unknown>) =>
  request<LabTestDetail>(`${V1}/lab-tests/${enc(id)}`, {
    method: 'PUT',
    body: JSON.stringify(input),
  });
export const listLabOrders = (status = '', patientId = '') => {
  const params = new URLSearchParams();
  if (status) params.set('status', status);
  if (patientId) params.set('patient_id', patientId);
  const qs = params.toString();
  return request<LabOrderSummary[]>(`${V1}/lab-orders${qs ? `?${qs}` : ''}`);
};
export const cancelLabOrder = (id: string, reason: string) =>
  request<{ id: string; status: string }>(`${V1}/lab-orders/${enc(id)}/cancel`, {
    method: 'POST',
    body: JSON.stringify({ reason }),
  });

export const createLabOrder = (input: Record<string, unknown>, idempotencyKey?: string) =>
  request<LabOrder>(`${V1}/lab-orders`, {
    method: 'POST',
    headers: idempotencyKey ? { 'idempotency-key': idempotencyKey } : {},
    body: JSON.stringify(input),
  });
export const getLabOrder = (id: string) => request<LabOrderView>(`${V1}/lab-orders/${enc(id)}`);
export const recordLabSample = (id: string, input: Record<string, unknown>) =>
  request<LabSample>(`${V1}/lab-orders/${enc(id)}/samples`, {
    method: 'POST',
    body: JSON.stringify(input),
  });
export const enterLabResult = (id: string, input: Record<string, unknown>) =>
  request<LabResult>(`${V1}/lab-orders/${enc(id)}/results`, {
    method: 'POST',
    body: JSON.stringify(input),
  });
export const verifyLabOrder = (
  id: string,
  input: Record<string, unknown>,
  idempotencyKey?: string,
) =>
  request<LabOrderView>(`${V1}/lab-orders/${enc(id)}/verify`, {
    method: 'POST',
    headers: idempotencyKey ? { 'idempotency-key': idempotencyKey } : {},
    body: JSON.stringify(input),
  });
export const amendLabResult = (id: string, input: Record<string, unknown>) =>
  request<LabResult>(`${V1}/lab-results/${enc(id)}/amend`, {
    method: 'POST',
    body: JSON.stringify(input),
  });
export const patientLabResults = (patientId: string, verifiedOnly = true) =>
  request<LabResult[]>(
    `${V1}/patients/${enc(patientId)}/lab-results?verified_only=${verifiedOnly}`,
  );
export const patientLabTrend = (patientId: string, testId: string) =>
  request<LabResult[]>(`${V1}/patients/${enc(patientId)}/lab-results/trend?test_id=${enc(testId)}`);
