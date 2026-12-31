// Encounter workspace: notes, diagnoses, vitals and their settings.

import { enc, request, V1 } from './core';
import type { Patient } from './patients';
import type { PrescriptionView } from './pharmacy';
import type { LabOrderView } from './lab';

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

// ---- consultation ----
export const getEncounter = (id: string) => request<Encounter>(`${V1}/encounters/${enc(id)}`);
export const encounterDetail = (id: string) =>
  request<EncounterDetail>(`${V1}/encounters/${enc(id)}/detail`);

export const addVitals = (id: string, input: Record<string, unknown>) =>
  request<Vitals>(`${V1}/encounters/${enc(id)}/vitals`, {
    method: 'POST',
    body: JSON.stringify(input),
  });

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
