// Patients.

import { enc, request, V1 } from './core';
import type { Encounter } from './clinical';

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
