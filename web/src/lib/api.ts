export interface Note {
  id: string;
  title: string;
  body: string;
  created_at: number;
  updated_at: number;
}

export interface AppInfo {
  status: string;
  appName: string;
  version: string;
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

export function createNote(title: string, body: string): Promise<Note> {
  return request<Note>('/api/notes', {
    method: 'POST',
    body: JSON.stringify({ title, body }),
  });
}

export function updateNote(id: string, title: string, body: string): Promise<Note> {
  return request<Note>(`/api/notes/${encodeURIComponent(id)}`, {
    method: 'PUT',
    body: JSON.stringify({ title, body }),
  });
}

export function deleteNote(id: string): Promise<void> {
  return request<void>(`/api/notes/${encodeURIComponent(id)}`, { method: 'DELETE' });
}

export interface Message {
  id: string;
  room_id: string;
  sender_name: string;
  body: string;
  created_at: number;
}

export function listMessages(roomId = 'general', limit = 50): Promise<Message[]> {
  const q = `?room_id=${encodeURIComponent(roomId)}&limit=${limit}`;
  return request<Message[]>(`/api/messages${q}`);
}

export function createMessage(senderName: string, body: string, roomId = 'general'): Promise<Message> {
  return request<Message>('/api/messages', {
    method: 'POST',
    body: JSON.stringify({ room_id: roomId, sender_name: senderName, body }),
  });
}
