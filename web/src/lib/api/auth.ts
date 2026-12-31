// Auth + app-user management.

import { enc, request, V1 } from './core';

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
