export interface Note {
  id: string;
  title: string;
  body: string;
  created_at: number;
  updated_at: number;
  /** Client-only: created offline, waiting to sync. */
  pending?: boolean;
}

export interface AppInfo {
  status: string;
  appName: string;
  version: string;
  mode?: string;
}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(path, {
    credentials: 'same-origin',
    headers: { 'Content-Type': 'application/json' },
    ...init,
  });
  if (!res.ok) {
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

export function getHealth(): Promise<AppInfo> {
  return request<AppInfo>('/api/health');
}

export function listNotes(search = ''): Promise<Note[]> {
  const q = search.trim() ? `?search=${encodeURIComponent(search)}` : '';
  return request<Note[]>(`/api/notes${q}`);
}

export function createNote(title: string, body: string, id?: string): Promise<Note> {
  return request<Note>('/api/notes', {
    method: 'POST',
    body: JSON.stringify({ id, title, body }),
  });
}

export function updateNote(
  id: string,
  title: string,
  body: string,
  expectedUpdatedAt: number,
): Promise<Note> {
  return request<Note>(`/api/notes/${encodeURIComponent(id)}`, {
    method: 'PUT',
    body: JSON.stringify({ title, body, expected_updated_at: expectedUpdatedAt }),
  });
}

export interface Diagnostics {
  appName: string;
  version: string;
  port: number;
  lan: boolean;
  lanHostname: string;
  dataDir: string;
  dbPath: string;
  dbSizeBytes: number;
  noteCount: number;
  integrity: string;
  uptimeSecs: number;
}

export function getDiagnostics(): Promise<Diagnostics> {
  return request<Diagnostics>('/api/diagnostics');
}

export async function getLogs(n = 200): Promise<string> {
  const res = await fetch(`/api/diagnostics/logs?n=${n}`, { credentials: 'same-origin' });
  if (!res.ok) throw new Error(`Request failed (${res.status})`);
  return res.text();
}

export interface ImportPreview {
  creates: number;
  updates: number;
  deletes: number;
  skips: number;
  conflicts: string[];
}

export function previewImport(payload: unknown): Promise<ImportPreview> {
  return request<ImportPreview>('/api/import/preview', {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function applyImport(payload: unknown): Promise<ImportPreview> {
  return request<ImportPreview>('/api/import/apply', {
    method: 'POST',
    body: JSON.stringify(payload),
  });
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

export function deleteNote(id: string): Promise<void> {
  return request<void>(`/api/notes/${encodeURIComponent(id)}`, { method: 'DELETE' });
}

