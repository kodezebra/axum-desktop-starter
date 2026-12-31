// Clinic REST client. Wire shapes mirror the Rust domain types
// (snake_case fields, UUIDs as strings, timestamps as RFC3339).

export interface CurrentUser {
  user_id: string;
  username: string;
  role: string;
  staff_id: string | null;
  must_change: boolean;
}

export interface PublicUser {
  username: string;
  display_name: string;
  role: string;
  credential_kind: string;
}

export interface AppUser {
  id: string;
  staff_id: string | null;
  username: string;
  role: string;
  credential_kind: string;
  active: boolean;
  must_change: boolean;
  created_at: string;
  updated_at: string;
}

export interface LoginResult extends CurrentUser {
  token: string;
}

export interface Patient {
  id: string;
  patient_number: string;
  first_name: string;
  middle_name: string | null;
  last_name: string;
  sex: string;
  date_of_birth: string | null;
  /** True when the date of birth was derived from a stated age. */
  dob_estimated?: boolean;
  phone: string | null;
  address: string | null;
  next_of_kin: string | null;
  next_of_kin_phone: string | null;
  allergies: string | null;
  blood_group: string | null;
  chronic_conditions: string | null;
  billing_account_id: string | null;
  archived_at: string | null;
  created_at: string;
  updated_at: string;
}

export interface Appointment {
  id: string;
  patient_id: string;
  appointment_date: string;
  appointment_time: string | null;
  reason: string | null;
  status: string;
  created_by: string | null;
  created_at: string;
}

// Server flattens `appointment` (#[serde(flatten)]): fields sit at top level.
export interface AppointmentView extends Appointment {
  patient_number: string;
  patient_name: string;
}

export interface QueueEntry {
  id: string;
  patient_id: string;
  encounter_id: string | null;
  queue_date: string;
  department: string;
  priority: string;
  status: string;
  created_at: string;
  called_at: string | null;
  completed_at: string | null;
}

// Server flattens `entry` (#[serde(flatten)]): fields sit at top level.
export interface QueueEntryView extends QueueEntry {
  patient_number: string;
  patient_name: string;
  allergies: string | null;
  vitals_summary: string | null;
  vitals_recorded_at: string | null;
  chief_complaint: string | null;
  pending_lab_count: number;
  completed_lab_count: number;
  invoice_id: string | null;
  invoice_status: string | null;
  invoice_balance: number | null;
  has_billing_account: boolean;
}

/** Vitals recorded at triage against a queue entry (no encounter yet). */
export interface TriageVitals {
  id: string;
  queue_id: string;
  encounter_id: string | null;
  chief_complaint: string | null;
  recorded_by: string | null;
  temperature: number | null;
  blood_pressure_systolic: number | null;
  blood_pressure_diastolic: number | null;
  pulse: number | null;
  respiratory_rate: number | null;
  spo2: number | null;
  weight: number | null;
  height: number | null;
  blood_glucose: number | null;
  pain_score: number | null;
  recorded_at: string;
}

export interface Encounter {
  id: string;
  patient_id: string;
  encounter_number: string;
  encounter_type: string;
  status: string;
  clinician_id: string | null;
  started_at: string;
  closed_at: string | null;
  created_at: string;
}

export interface Vitals {
  id: string;
  encounter_id: string;
  recorded_by: string | null;
  temperature: number | null;
  blood_pressure_systolic: number | null;
  blood_pressure_diastolic: number | null;
  pulse: number | null;
  respiratory_rate: number | null;
  spo2: number | null;
  weight: number | null;
  height: number | null;
  blood_glucose: number | null;
  pain_score: number | null;
  recorded_at: string;
}

export interface ClinicalNote {
  id: string;
  encounter_id: string;
  author_id: string | null;
  subjective: string;
  objective: string;
  assessment: string;
  plan: string;
  chief_complaint: string;
  hpc: string;
  ros: string;
  exam_general: string;
  exam_local: string;
  status: string;
  created_at: string;
  updated_at: string;
  signed_at: string | null;
}

export interface Diagnosis {
  id: string;
  encounter_id: string;
  icd10_code: string | null;
  description: string;
  diagnosis_type: string;
  catalogue_id: string | null;
  created_by: string | null;
  created_at: string;
}

export interface DiagnosisCatalogueEntry {
  id: string;
  icd10_code: string | null;
  description: string;
  category: string;
  subcategory: string | null;
  keywords: string;
  tier: string;
  is_seeded: boolean;
  is_active: boolean;
  created_by: string | null;
  created_at: string;
}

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

export interface Invoice {
  id: string;
  patient_id: string;
  encounter_id: string | null;
  invoice_number: string;
  status: string;
  subtotal: number;
  discount: number;
  discount_reason: string | null;
  total: number;
  billing_account_id: string | null;
  due_date: string | null;
  created_by: string | null;
  created_at: string;
}

export interface InvoiceItem {
  id: string;
  invoice_id: string;
  description: string;
  item_type: string;
  reference_id: string | null;
  quantity: number;
  unit_price: number;
  total: number;
}

export interface Payment {
  id: string;
  invoice_id: string;
  receipt_number: string;
  amount: number;
  payment_method: string;
  reference_number: string | null;
  received_by: string | null;
  created_at: string;
  account_payment_id: string | null;
  voided_at: string | null;
  void_reason: string | null;
  voided_by: string | null;
}

/** Server flattens `payment`: identity fields sit at top level. */
export interface PaymentView extends Payment {
  invoice_number: string;
  invoice_status: string;
  patient_number: string;
  patient_name: string;
  received_by_name: string | null;
}
export const listPayments = (params: { from?: string; to?: string; q?: string; method?: string } = {}) => {
  const qs = new URLSearchParams();
  if (params.from) qs.set('from', params.from);
  if (params.to) qs.set('to', params.to);
  if (params.q) qs.set('q', params.q);
  if (params.method) qs.set('method', params.method);
  const suffix = qs.toString();
  return request<PaymentView[]>(`${V1}/payments${suffix ? `?${suffix}` : ''}`);
};

export interface UnchargedCharge {
  kind: string;
  ref_id: string;
  ref_number: string;
  patient_name: string;
  encounter_id: string | null;
  amount: number;
  created_at: string;
}
export const listUncharged = () => request<UnchargedCharge[]>(`${V1}/uncharged-charges`);
export const postUncharged = (kind: string, refId: string) =>
  request<InvoiceDetail>(`${V1}/uncharged-charges/${kind}/${enc(refId)}/post`, { method: 'POST', body: '{}' });
export const voidPayment = (invoiceId: string, paymentId: string, reason: string) =>
  request<Payment>(`${V1}/invoices/${enc(invoiceId)}/payments/${enc(paymentId)}/void`, {
    method: 'POST',
    body: JSON.stringify({ reason }),
  });

export interface InvoiceDetail {
  invoice: Invoice;
  items: InvoiceItem[];
  payments: Payment[];
  paid_total: number;
  balance: number;
}

export interface BillingAccount {
  id: string;
  account_number: string;
  name: string;
  account_type: string;
  contact_person: string | null;
  phone: string | null;
  payment_terms: string;
  terms_days: number | null;
  notes: string | null;
  active: boolean;
  created_at: string;
  updated_at: string;
}

export interface AccountSummary {
  account: BillingAccount;
  total_billed: number;
  total_paid: number;
  balance_owed: number;
  unallocated_credit: number;
  overdue_count: number;
  open_invoice_count: number;
}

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

export interface StaffMember {
  id: string;
  full_name: string;
  phone: string | null;
  job_title: string;
  status: string;
  start_date: string | null;
  monthly_gross_ugx: number;
  created_at: string;
  updated_at: string;
}

export interface PayrollPreviewItem {
  staff_id: string;
  staff_name: string;
  job_title: string;
  status: string;
  payable: boolean;
  gross_ugx: number;
  paye_ugx: number;
  nssf_employee_ugx: number;
  nssf_employer_ugx: number;
  net_ugx: number;
}

export interface PayrollPreview {
  period: string;
  items: PayrollPreviewItem[];
  total_gross_ugx: number;
  total_paye_ugx: number;
  total_nssf_employee_ugx: number;
  total_nssf_employer_ugx: number;
  total_net_ugx: number;
}

export interface PayrollRun {
  id: string;
  period: string;
  total_gross_ugx: number;
  total_paye_ugx: number;
  total_nssf_employee_ugx: number;
  total_nssf_employer_ugx: number;
  total_net_ugx: number;
  created_at: string;
}

export interface PayrollItem {
  id: string;
  payroll_run_id: string;
  staff_id: string;
  staff_name: string;
  job_title: string;
  gross_ugx: number;
  paye_ugx: number;
  nssf_employee_ugx: number;
  nssf_employer_ugx: number;
  net_ugx: number;
  created_at: string;
}

export interface PayrollRunDetail {
  run: PayrollRun;
  items: PayrollItem[];
}

export interface EncounterDetail {
  encounter: Encounter;
  patient: Patient;
  vitals: Vitals[];
  notes: ClinicalNote[];
  diagnoses: Diagnosis[];
  prescriptions: PrescriptionView[];
  lab_orders: LabOrderView[];
  triage_complaint: string | null;
}

export interface DashboardSummary {
  waiting_today: number;
  in_progress_today: number;
  encounters_today: number;
  pending_prescriptions: number;
  pending_lab_orders: number;
  unpaid_invoices: number;
  outstanding_ugx: number;
  expiring_batches_30d: number;
  low_stock_medicines: number;
}

export interface Diagnostics {
  appName: string;
  version: string;
  port: number;
  lan: boolean;
  lanHostname: string;
  lanUrl: string | null;
  mode?: string;
  dataDir: string;
  dbPath: string;
  dbSizeBytes: number;
  referenceDbPath?: string;
  referenceDbSizeBytes?: number;
  referenceDatasets?: { dataset: string; version: string; recordCount: number }[];
  patientCount: number;
  integrity: string;
  referenceIntegrity?: string;
  uptimeSecs: number;
}

async function requestOnce<T>(path: string, init?: RequestInit): Promise<T> {
  // Hard timeout so a busy/locked server surfaces an error instead of
  // leaving screens on spinners forever. Caller signals still work.
  const ctrl = new AbortController();
  let timedOut = false;
  const onAbort = () => ctrl.abort();
  init?.signal?.addEventListener('abort', onAbort, { once: true });
  const timer = window.setTimeout(() => {
    timedOut = true;
    ctrl.abort();
  }, 15000);
  let res: Response;
  try {
    res = await fetch(path, {
      credentials: 'same-origin',
      ...init,
      signal: ctrl.signal,
      headers: { 'Content-Type': 'application/json', ...(init?.headers ?? {}) },
    });
  } catch (e) {
    if (timedOut) throw new Error('Request timed out after 15s — the server may be busy. Please try again.');
    throw e;
  } finally {
    window.clearTimeout(timer);
    init?.signal?.removeEventListener('abort', onAbort);
  }
  if (!res.ok) {
    if (res.status === 401 && !path.startsWith('/api/v1/auth/')) {
      window.dispatchEvent(new Event('auth-expired'));
    }
    let message = `Request failed (${res.status})`;
    try {
      const data = (await res.json()) as { error?: string };
      if (data.error) message = data.error;
    } catch {
      // keep default message
    }
    throw new Error(message);
  }
  if (res.status === 204) return undefined as T;
  return (await res.json()) as T;
}

// In-flight GET dedupe: identical concurrent GETs (refetch storms
// from SSE resyncs + focus + own mutations) share one request
// instead of queueing duplicates behind the server DB lock.
const inflightGets = new Map<string, Promise<unknown>>();
function request<T>(path: string, init?: RequestInit): Promise<T> {
  const method = (init?.method ?? 'GET').toUpperCase();
  if (method !== 'GET' || init?.body) return requestOnce<T>(path, init);
  const existing = inflightGets.get(path);
  if (existing) return existing as Promise<T>;
  const promise = requestOnce<unknown>(path, init).finally(() => {
    inflightGets.delete(path);
  });
  inflightGets.set(path, promise);
  return promise as Promise<T>;
}

const enc = encodeURIComponent;
const V1 = '/api/v1';

// ---- auth (app users: fixed roles, PIN/password by role) ----
export const authStatus = () => request<{ needs_setup: boolean }>(`${V1}/auth/status`);
export const publicUsers = () => request<PublicUser[]>(`${V1}/auth/users`);
export const login = (username: string, credential: string) =>
  request<LoginResult>(`${V1}/auth/login`, {
    method: 'POST',
    body: JSON.stringify({ username, credential }),
  });
export const bootstrapAdmin = (input: {
  username: string;
  credential: string;
  role?: string;
}) =>
  request<AppUser>(`${V1}/auth/bootstrap-admin`, {
    method: 'POST',
    body: JSON.stringify({ role: 'ADMIN', ...input }),
  });
export const logout = () =>
  request(`${V1}/auth/logout`, { method: 'POST' }).catch(() => {});
export const me = () => request<CurrentUser>(`${V1}/auth/me`);
export const changeCredential = (current: string, next: string) =>
  request<CurrentUser>(`${V1}/auth/change-credential`, {
    method: 'POST',
    body: JSON.stringify({ current, new_credential: next }),
  });
export const listAppUsers = () => request<AppUser[]>(`${V1}/users`);
export const createAppUser = (input: {
  username: string;
  credential: string;
  role: string;
  staff_id?: string | null;
}) =>
  request<AppUser>(`${V1}/users`, {
    method: 'POST',
    body: JSON.stringify({ staff_id: null, ...input }),
  });
export const resetCredential = (id: string, credential: string) =>
  request<AppUser>(`${V1}/users/${enc(id)}/credential`, {
    method: 'POST',
    body: JSON.stringify({ credential }),
  });
export const setUserActive = (id: string, active: boolean) =>
  request<AppUser>(`${V1}/users/${enc(id)}/active`, {
    method: 'POST',
    body: JSON.stringify({ active }),
  });

// ---- patients ----
export const listPatients = (q = '', includeArchived = false) => {
  const params = new URLSearchParams();
  if (q.trim()) params.set('q', q.trim());
  if (includeArchived) params.set('include_archived', 'true');
  const qs = params.toString();
  return request<Patient[]>(`${V1}/patients${qs ? `?${qs}` : ''}`);
};
export const archivePatient = (id: string) =>
  request<Patient>(`${V1}/patients/${enc(id)}/archive`, { method: 'POST', body: JSON.stringify({}) });
export const restorePatient = (id: string) =>
  request<Patient>(`${V1}/patients/${enc(id)}/restore`, { method: 'POST', body: JSON.stringify({}) });
export const getPatient = (id: string) => request<Patient>(`${V1}/patients/${enc(id)}`);
export const createPatient = (input: Record<string, unknown>, idempotencyKey?: string) =>
  request<Patient>(`${V1}/patients`, {
    method: 'POST',
    headers: idempotencyKey ? { 'idempotency-key': idempotencyKey } : {},
    body: JSON.stringify(input),
  });
export const updatePatient = (id: string, input: Record<string, unknown>) =>
  request<Patient>(`${V1}/patients/${enc(id)}`, {
    method: 'PUT',
    body: JSON.stringify(input),
  });
export const patientEncounters = (id: string) =>
  request<Encounter[]>(`${V1}/patients/${enc(id)}/encounters`);

// ---- queue & appointments ----
export const listAppointments = (date?: string) =>
  request<AppointmentView[]>(`${V1}/appointments${date ? `?date=${enc(date)}` : ''}`);
export const createAppointment = (input: Record<string, unknown>) =>
  request<Appointment>(`${V1}/appointments`, {
    method: 'POST',
    body: JSON.stringify(input),
  });
export const cancelAppointment = (id: string) =>
  request<Appointment>(`${V1}/appointments/${enc(id)}/cancel`, { method: 'POST' });
export const checkInAppointment = (id: string) =>
  request<QueueEntry>(`${V1}/appointments/${enc(id)}/check-in`, { method: 'POST' });
export const listQueue = (date?: string) =>
  request<QueueEntryView[]>(`${V1}/queue${date ? `?date=${enc(date)}` : ''}`);
export const createQueueEntry = (input: Record<string, unknown>) =>
  request<QueueEntry>(`${V1}/queue`, {
    method: 'POST',
    body: JSON.stringify(input),
  });
export const updateQueueEntry = (id: string, input: { priority?: string; department?: string }) =>
  request<QueueEntry>(`${V1}/queue/${enc(id)}`, {
    method: 'PATCH',
    body: JSON.stringify(input),
  });

export const callQueue = (id: string) =>
  request<QueueEntry>(`${V1}/queue/${enc(id)}/call`, { method: 'POST' });
export const startQueue = (id: string) =>
  request<Encounter>(`${V1}/queue/${enc(id)}/start`, { method: 'POST' });
export const cancelQueue = (id: string) =>
  request<QueueEntry>(`${V1}/queue/${enc(id)}/cancel`, { method: 'POST' });
export const noShowQueue = (id: string) =>
  request<QueueEntry>(`${V1}/queue/${enc(id)}/no-show`, { method: 'POST' });

// ---- consultation ----
export const getEncounter = (id: string) => request<Encounter>(`${V1}/encounters/${enc(id)}`);
export const encounterDetail = (id: string) =>
  request<EncounterDetail>(`${V1}/encounters/${enc(id)}/detail`);
/** Latest vitals recorded at triage for this queue entry, if any. */
export const getTriageVitals = (queueId: string) =>
  request<TriageVitals | null>(`${V1}/queue/${enc(queueId)}/triage-vitals`);
/** Triage vitals against a queue entry; adopted by the encounter on Start. */
export const recordTriageVitals = (queueId: string, input: Record<string, unknown>) =>
  request<TriageVitals>(`${V1}/queue/${enc(queueId)}/triage-vitals`, {
    method: 'POST',
    body: JSON.stringify(input),
  });
export const addVitals = (id: string, input: Record<string, unknown>) =>
  request<Vitals>(`${V1}/encounters/${enc(id)}/vitals`, {
    method: 'POST',
    body: JSON.stringify(input),
  });
export interface NotePhrase {
  id: string;
  user_id: string;
  abbreviation: string;
  expansion: string;
  created_at: string;
  updated_at: string;
}
export interface VitalsDefaults {
  temp_low: number;
  temp_high: number;
  systolic_low: number;
  systolic_high: number;
  diastolic_low: number;
  diastolic_high: number;
  pulse_low: number;
  pulse_high: number;
  resp_low: number;
  resp_high: number;
  spo2_low: number;
  spo2_high: number;
  glucose_low: number;
  glucose_high: number;
  pain_high: number;
}
export const getVitalsDefaults = () => request<VitalsDefaults>(`${V1}/settings/vitals-defaults`);
export const setVitalsDefaults = (defaults: VitalsDefaults) =>
  request<VitalsDefaults>(`${V1}/settings/vitals-defaults`, {
    method: 'PUT',
    body: JSON.stringify(defaults),
  });

export const listNotePhrases = () => request<NotePhrase[]>(`${V1}/note-phrases`);
export const createNotePhrase = (abbreviation: string, expansion: string) =>
  request<NotePhrase>(`${V1}/note-phrases`, {
    method: 'POST',
    body: JSON.stringify({ abbreviation, expansion }),
  });
export const deleteNotePhrase = (id: string) =>
  request<{ deleted: boolean }>(`${V1}/note-phrases/${enc(id)}`, { method: 'DELETE' });

export const createClinicalNote = (id: string, input: Record<string, unknown>) =>
  request<ClinicalNote>(`${V1}/encounters/${enc(id)}/notes`, {
    method: 'POST',
    body: JSON.stringify(input),
  });
export const updateClinicalNote = (id: string, input: Record<string, unknown>) =>
  request<ClinicalNote>(`${V1}/clinical-notes/${enc(id)}`, {
    method: 'PUT',
    body: JSON.stringify(input),
  });
export const signClinicalNote = (id: string) =>
  request<ClinicalNote>(`${V1}/clinical-notes/${enc(id)}/sign`, { method: 'POST' });
export const addDiagnosis = (id: string, input: Record<string, unknown>) =>
  request<Diagnosis>(`${V1}/encounters/${enc(id)}/diagnoses`, {
    method: 'POST',
    body: JSON.stringify(input),
  });
export const removeDiagnosis = (id: string, diagnosisId: string) =>
  request<{ deleted: boolean }>(`${V1}/encounters/${enc(id)}/diagnoses/${enc(diagnosisId)}`, {
    method: 'DELETE',
  });
export const listDiagnosisCatalogue = (q = '', category = '') => {
  const params = new URLSearchParams();
  if (q) params.set('q', q);
  if (category) params.set('category', category);
  const qs = params.toString();
  return request<DiagnosisCatalogueEntry[]>(`${V1}/diagnoses/catalogue${qs ? `?${qs}` : ''}`);
};
export const createDiagnosisCatalogue = (input: Record<string, unknown>) =>
  request<DiagnosisCatalogueEntry>(`${V1}/diagnoses/catalogue`, {
    method: 'POST',
    body: JSON.stringify(input),
  });
export const closeEncounter = (id: string) =>
  request<Encounter>(`${V1}/encounters/${enc(id)}/close`, { method: 'POST' });
export const dashboard = () => request<DashboardSummary>(`${V1}/dashboard`);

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

// ---- billing & accounts ----
export const getConsultationFee = () =>
  request<{ consultation_fee_ugx: number }>(`${V1}/settings/consultation-fee`);
export const setConsultationFee = (feeUgx: number) =>
  request<{ consultation_fee_ugx: number }>(`${V1}/settings/consultation-fee`, {
    method: 'PUT',
    body: JSON.stringify({ price_ugx: feeUgx }),
  });
/** `per_service`: cashier collects step by step (default).
 *  `checkout`: patient pays once at the end of the visit. */
export type BillingMode = 'per_service' | 'checkout';
export const getBillingMode = () =>
  request<{ billing_mode: BillingMode }>(`${V1}/settings/billing-mode`);
export const setBillingMode = (mode: BillingMode) =>
  request<{ billing_mode: BillingMode }>(`${V1}/settings/billing-mode`, {
    method: 'PUT',
    body: JSON.stringify({ billing_mode: mode }),
  });
/** Read-only visit bill for an encounter (null until first charge). */
export const getEncounterBill = (encounterId: string) =>
  request<InvoiceDetail | null>(`${V1}/encounters/${enc(encounterId)}/bill`);
/** Cancel a lab charge taken at order time, before sampling. */
export const cancelPendingLabCharge = (orderId: string) =>
  request<InvoiceDetail>(`${V1}/lab-orders/${enc(orderId)}/cancel-pending-charge`, {
    method: 'POST',
    body: '{}',
  });
/** Facility identity printed on invoices and lab results. */
export interface FacilityProfile {
  name: string;
  phone: string;
  address: string;
  city: string;
  email: string;
  website: string;
  tax_id: string;
  receipt_footer: string;
  invoice_paper: string;
  lab_paper: string;
  show_icd_refs: boolean;
  logo_data_url: string | null;
}
export const getFacility = () => request<FacilityProfile>(`${V1}/settings/facility`);
export const setFacility = (profile: FacilityProfile) =>
  request<FacilityProfile>(`${V1}/settings/facility`, {
    method: 'PUT',
    body: JSON.stringify(profile),
  });
export const ensureInvoice = (encounterId: string, idempotencyKey?: string) =>
  request<InvoiceDetail>(`${V1}/encounters/${enc(encounterId)}/invoice`, {
    method: 'POST',
    headers: idempotencyKey ? { 'idempotency-key': idempotencyKey } : {},
    body: '{}',
  });
/** Server flattens `invoice`: fields sit at top level. */
export interface InvoiceView extends Invoice {
  patient_number: string;
  patient_name: string;
  paid_total: number;
  balance: number;
  /** First unpaid charge step (CONSULTATION / LABORATORY / MEDICINE). */
  next_due_type?: string | null;
  next_due_label?: string | null;
  next_due_amount?: number;
}
export const listInvoices = (status = '') =>
  request<InvoiceView[]>(`${V1}/invoices${status ? `?status=${enc(status)}` : ''}`);
export const getInvoice = (id: string) => request<InvoiceDetail>(`${V1}/invoices/${enc(id)}`);
export const recordInvoicePayment = (
  id: string,
  input: Record<string, unknown>,
  idempotencyKey?: string,
) =>
  request<Payment>(`${V1}/invoices/${enc(id)}/payments`, {
    method: 'POST',
    headers: idempotencyKey ? { 'idempotency-key': idempotencyKey } : {},
    body: JSON.stringify(input),
  });
export const applyInvoiceDiscount = (id: string, input: Record<string, unknown>) =>
  request<InvoiceDetail>(`${V1}/invoices/${enc(id)}/discount`, {
    method: 'POST',
    body: JSON.stringify(input),
  });
export const assignInvoiceAccount = (id: string, billingAccountId: string | null) =>
  request<InvoiceDetail>(`${V1}/invoices/${enc(id)}/account`, {
    method: 'POST',
    body: JSON.stringify({ billing_account_id: billingAccountId }),
  });
export const setInvoiceDueDate = (id: string, dueDate: string | null) =>
  request<InvoiceDetail>(`${V1}/invoices/${enc(id)}/due-date`, {
    method: 'POST',
    body: JSON.stringify({ due_date: dueDate }),
  });
export const listAccounts = () => request<AccountSummary[]>(`${V1}/accounts`);
export const createAccount = (input: Record<string, unknown>) =>
  request<BillingAccount>(`${V1}/accounts`, {
    method: 'POST',
    body: JSON.stringify(input),
  });
export const getAccount = (id: string) => request<BillingAccount>(`${V1}/accounts/${enc(id)}`);
export const updateAccount = (id: string, input: Record<string, unknown>) =>
  request<BillingAccount>(`${V1}/accounts/${enc(id)}`, {
    method: 'PUT',
    body: JSON.stringify(input),
  });
export const accountSummary = (id: string) =>
  request<AccountSummary>(`${V1}/accounts/${enc(id)}/summary`);
export const accountInvoices = (id: string) =>
  request<Invoice[]>(`${V1}/accounts/${enc(id)}/invoices`);
export const recordAccountPayment = (
  id: string,
  input: Record<string, unknown>,
  idempotencyKey?: string,
) =>
  request<Payment>(`${V1}/accounts/${enc(id)}/payments`, {
    method: 'POST',
    headers: idempotencyKey ? { 'idempotency-key': idempotencyKey } : {},
    body: JSON.stringify(input),
  });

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

// ---- staff & payroll ----
export const listStaff = (q = '') =>
  request<StaffMember[]>(`${V1}/staff${q.trim() ? `?q=${enc(q.trim())}` : ''}`);
export const createStaff = (input: Record<string, unknown>) =>
  request<StaffMember>(`${V1}/staff`, {
    method: 'POST',
    body: JSON.stringify(input),
  });
export const updateStaff = (id: string, input: Record<string, unknown>) =>
  request<StaffMember>(`${V1}/staff/${enc(id)}`, {
    method: 'PUT',
    body: JSON.stringify(input),
  });
export const payrollPreview = (period: string) =>
  request<PayrollPreview>(`${V1}/payroll/preview?period=${enc(period)}`);
export const listPayrollRuns = () => request<PayrollRun[]>(`${V1}/payroll/runs`);
export const finalizePayroll = (period: string, idempotencyKey?: string) =>
  request<PayrollRunDetail>(`${V1}/payroll/runs`, {
    method: 'POST',
    headers: idempotencyKey ? { 'idempotency-key': idempotencyKey } : {},
    body: JSON.stringify({ period }),
  });
export const getPayrollRun = (id: string) =>
  request<PayrollRunDetail>(`${V1}/payroll/runs/${enc(id)}`);

// ---- operations (diagnostics / backup / restore / system) ----
export const getHealth = () => request<{ status: string; appName: string; version: string; mode?: string }>('/api/health');
export const getDiagnostics = () => request<Diagnostics>('/api/diagnostics');
export async function getLogs(n = 200): Promise<string> {
  const res = await fetch(`/api/diagnostics/logs?n=${n}`, { credentials: 'same-origin' });
  if (!res.ok) throw new Error(`Request failed (${res.status})`);
  return res.text();
}
export async function downloadBackup(): Promise<void> {
  const res = await fetch('/api/backup', { credentials: 'same-origin' });
  if (!res.ok) throw new Error(`Request failed (${res.status})`);
  const blob = await res.blob();
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = `droryx-backup-${Date.now()}.db`;
  a.click();
  URL.revokeObjectURL(url);
}
export async function restoreDatabase(file: File): Promise<void> {
  const res = await fetch('/api/restore', {
    method: 'POST',
    credentials: 'same-origin',
    headers: { 'Content-Type': 'application/octet-stream' },
    body: await file.arrayBuffer(),
  });
  if (!res.ok) {
    let message = `Request failed (${res.status})`;
    try {
      const data = (await res.json()) as { error?: string };
      if (data.error) message = data.error;
    } catch {}
    throw new Error(message);
  }
}
export const restartServer = () => request('/api/system/restart', { method: 'POST' });
export const quitServer = () => request('/api/system/quit', { method: 'POST' });

// ---- formatting helpers ----
export const ugx = (n: number) => `UGX ${n.toLocaleString()}`;
export const fmtDate = (iso: string | null | undefined) =>
  iso ? new Date(iso).toLocaleString([], { dateStyle: 'medium', timeStyle: 'short' }) : '—';
export const fmtDateOnly = (iso: string | null | undefined) =>
  iso ? new Date(iso).toLocaleDateString([], { dateStyle: 'medium' }) : '—';
export const uuid = () =>
  crypto.randomUUID?.() ??
  'xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx'.replace(/[xy]/g, (c) => {
    const r = (Math.random() * 16) | 0;
    return (c === 'x' ? r : (r & 0x3) | 0x8).toString(16);
  });

// ---- references ----
export interface ReferenceHit {
  id: string;
  kind: string;
  code: string | null;
  title: string;
  subtitle: string | null;
  origin: 'standard' | 'custom';
  enabled: boolean;
  overridden: boolean;
  deprecated: boolean;
}

export interface FacilityReferenceEntry {
  id: string;
  kind: string;
  standardRefId: string;
  enabled: boolean;
  displayNameOverride: string | null;
  descriptionOverride: string | null;
  settings: unknown;
  updatedBy: string | null;
  updatedAt: string;
}

export interface ReferenceDatasetInfo {
  dataset: string;
  source: string;
  version: string;
  releaseDate: string | null;
  license: string;
  recordCount: number;
  importedAt: string;
}

export interface ReferenceImportHistory {
  id: string;
  dataset: string;
  version: string;
  status: string;
  error: string | null;
  startedAt: string;
  finishedAt: string | null;
}

export interface ReferenceDatasets {
  schemaVersion: number;
  datasetFormatVersion: number;
  datasets: ReferenceDatasetInfo[];
  imports: ReferenceImportHistory[];
}

export interface ReferenceImportOutcome {
  dataset: string;
  version: string;
  recordCount: number;
  deprecated: number;
  checksum: string;
}

/** Change-history rows use the audit log's snake_case shape. */
export interface ReferenceAudit {
  id: string;
  actor_device_id: string;
  action: string;
  entity_type: string;
  entity_id: string;
  details: string | null;
  created_at: string;
}

export const searchReferences = (q = '', kind = '', limit = 50) => {
  const params = new URLSearchParams();
  if (q) params.set('q', q);
  if (kind) params.set('kind', kind);
  params.set('limit', String(limit));
  return request<ReferenceHit[]>(`${V1}/references/search?${params.toString()}`);
};

export const listFacilityReferences = (kind = '') =>
  request<FacilityReferenceEntry[]>(
    `${V1}/references/facility${kind ? `?kind=${encodeURIComponent(kind)}` : ''}`,
  );

export const setFacilityReference = (
  kind: string,
  id: string,
  input: {
    enabled: boolean;
    displayNameOverride?: string | null;
    descriptionOverride?: string | null;
    settings?: unknown;
  },
) =>
  request<FacilityReferenceEntry>(
    `${V1}/references/facility/${encodeURIComponent(kind)}/${encodeURIComponent(id)}`,
    { method: 'PUT', body: JSON.stringify(input) },
  );

export const restoreFacilityReference = (kind: string, id: string) =>
  request<{ restored: boolean }>(
    `${V1}/references/facility/${encodeURIComponent(kind)}/${encodeURIComponent(id)}`,
    { method: 'DELETE' },
  );

export const getReferenceDatasets = () =>
  request<ReferenceDatasets>(`${V1}/references/datasets`);

export const importReferenceDataset = (payload: unknown) =>
  request<ReferenceImportOutcome>(`${V1}/references/import`, {
    method: 'POST',
    body: JSON.stringify(payload),
  });

export const referenceHistory = (kind = '', id = '') => {
  const params = new URLSearchParams();
  if (kind) params.set('kind', kind);
  if (id) params.set('id', id);
  return request<ReferenceAudit[]>(
    `${V1}/references/history${params.toString() ? `?${params.toString()}` : ''}`,
  );
};
