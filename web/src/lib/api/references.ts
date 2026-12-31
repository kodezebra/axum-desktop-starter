// Clinical reference library: search, facility overrides, datasets and history.

import { request, V1 } from './core';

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
