import type { CurrentUser, Patient } from './api';

export type Screen =
  | 'dashboard'
  | 'patients'
  | 'queue'
  | 'consultation'
  | 'pharmacy'
  | 'laboratory'
  | 'billing'
  | 'accounts'
  | 'staff'
  | 'payroll'
  | 'users'
  | 'network'
  | 'settings';

/** Fixed role -> workspace matrix; mirrors server `role_can`. */
export function roleCan(role: string | undefined, area: string): boolean {
  if (!role) return false;
  if (role === 'ADMIN') return true;
  switch (role) {
    case 'RECEPTION':
      return ['patients', 'queue', 'billing'].includes(area);
    case 'CLINICIAN':
      return ['patients', 'consultation', 'laboratory'].includes(area);
    case 'NURSE':
      return ['queue', 'consultation'].includes(area);
    case 'PHARMACY':
      return ['patients', 'pharmacy'].includes(area);
    case 'BILLING':
      return ['patients', 'billing', 'accounts'].includes(area);
    case 'LABORATORY':
      return ['patients', 'laboratory'].includes(area);
    default:
      return false;
  }
}

export function roleLabel(role: string): string {
  const labels: Record<string, string> = {
    ADMIN: 'Administrator',
    RECEPTION: 'Reception',
    CLINICIAN: 'Clinician',
    NURSE: 'Nurse',
    PHARMACY: 'Pharmacy',
    BILLING: 'Billing',
    LABORATORY: 'Laboratory',
    NONE: 'No app access',
  };
  return labels[role] ?? role;
}

export const store = $state({
  user: null as CurrentUser | null,
  screen: 'dashboard' as Screen,
  patient: null as Patient | null,
  encounterId: '',
  billingInvoiceId: '',
  online: true,
  toast: '',
  toastKind: 'ok' as 'ok' | 'err',
  /** Bumped on every SSE resync so screens refetch. */
  refreshTick: 0,
  theme: (localStorage.getItem('droryx-theme') as 'light' | 'dark' | 'contrast') || 'light',
  zoom: Number(localStorage.getItem('droryx-zoom') || '100'),
});

export function showToast(message: string, kind: 'ok' | 'err' = 'ok') {
  store.toast = message;
  store.toastKind = kind;
  window.setTimeout(() => {
    if (store.toast === message) store.toast = '';
  }, 4500);
}

export function go(screen: Screen) {
  store.screen = screen;
}

export function selectPatient(patient: Patient | null) {
  store.patient = patient;
  store.encounterId = '';
}

export function applyTheme() {
  document.documentElement.dataset.theme = store.theme;
  document.documentElement.style.fontSize = `${store.zoom}%`;
  localStorage.setItem('droryx-theme', store.theme);
  localStorage.setItem('droryx-zoom', String(store.zoom));
}
