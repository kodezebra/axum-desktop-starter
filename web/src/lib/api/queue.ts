// Queue, appointments and triage vitals.

import { enc, request, V1 } from './core';
import type { Encounter } from './clinical';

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

// ---- triage vitals ----
/** Latest vitals recorded at triage for this queue entry, if any. */
export const getTriageVitals = (queueId: string) =>
  request<TriageVitals | null>(`${V1}/queue/${enc(queueId)}/triage-vitals`);
/** Triage vitals against a queue entry; adopted by the encounter on Start. */
export const recordTriageVitals = (queueId: string, input: Record<string, unknown>) =>
  request<TriageVitals>(`${V1}/queue/${enc(queueId)}/triage-vitals`, {
    method: 'POST',
    body: JSON.stringify(input),
  });
