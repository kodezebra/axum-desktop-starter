// Staff and payroll.

import { enc, request, V1 } from './core';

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
