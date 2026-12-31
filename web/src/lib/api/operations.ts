// Operations: health, diagnostics, logs, backup/restore and process control.

import { request } from './core';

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
