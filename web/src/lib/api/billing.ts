// Billing, invoices, payments, accounts and facility settings.

import { enc, request, V1 } from './core';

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

export interface UnchargedCharge {
  kind: string;
  ref_id: string;
  ref_number: string;
  patient_name: string;
  encounter_id: string | null;
  amount: number;
  created_at: string;
}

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

export const listPayments = (params: { from?: string; to?: string; q?: string; method?: string } = {}) => {
  const qs = new URLSearchParams();
  if (params.from) qs.set('from', params.from);
  if (params.to) qs.set('to', params.to);
  if (params.q) qs.set('q', params.q);
  if (params.method) qs.set('method', params.method);
  const suffix = qs.toString();
  return request<PaymentView[]>(`${V1}/payments${suffix ? `?${suffix}` : ''}`);
};

export const listUncharged = () => request<UnchargedCharge[]>(`${V1}/uncharged-charges`);
export const postUncharged = (kind: string, refId: string) =>
  request<InvoiceDetail>(`${V1}/uncharged-charges/${kind}/${enc(refId)}/post`, { method: 'POST', body: '{}' });
export const voidPayment = (invoiceId: string, paymentId: string, reason: string) =>
  request<Payment>(`${V1}/invoices/${enc(invoiceId)}/payments/${enc(paymentId)}/void`, {
    method: 'POST',
    body: JSON.stringify({ reason }),
  });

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
