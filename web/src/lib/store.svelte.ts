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

/** Accent palette families; ember is the default (:root/dark tokens). */
export type Palette = 'ember' | 'forest' | 'plum' | 'rose';

/** Table row density; comfortable is the base .tbl spacing. */
export type Density = 'compact' | 'comfortable' | 'large';

export const store = $state({
  user: null as CurrentUser | null,
  screen: 'dashboard' as Screen,
  patient: null as Patient | null,
  encounterId: '',
  billingInvoiceId: '',
  online: true,
  toasts: [] as ToastMsg[],
  /** Bumped on every SSE resync so screens refetch. */
  refreshTick: 0,
  /** Entity-granular resync: bumped with refreshTick; screens that
   *  show one record (e.g. Consultation) skip irrelevant entities. */
  changeSeq: 0,
  lastEntity: '',
  theme: (localStorage.getItem('droryx-theme') as 'light' | 'dark' | 'contrast') || 'light',
  palette: (['ember', 'forest', 'plum', 'rose'] as const).find((p) => p === localStorage.getItem('droryx-palette')) ?? 'ember',
  density: (['compact', 'comfortable', 'large'] as const).find((d) => d === localStorage.getItem('droryx-density')) ?? 'comfortable',
  zoom: Number(localStorage.getItem('droryx-zoom') || '100'),
});

export interface ToastMsg {
  id: number;
  kind: 'ok' | 'err';
  message: string;
  undo?: () => void;
}

let toastSeq = 0;

/** Stacked toasts: ok auto-dismiss 4s, err 8s, undoable 6s. */
export function showToast(message: string, kind: 'ok' | 'err' = 'ok', undo?: () => void) {
  const id = ++toastSeq;
  store.toasts = [...store.toasts.slice(-2), { id, kind, message, undo }];
  window.setTimeout(() => dismissToast(id), undo ? 6000 : kind === 'ok' ? 4000 : 8000);
}

export function dismissToast(id: number) {
  store.toasts = store.toasts.filter((t) => t.id !== id);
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
  document.documentElement.dataset.palette = store.palette;
  document.documentElement.dataset.density = store.density;
  document.documentElement.style.fontSize = `${store.zoom}%`;
  localStorage.setItem('droryx-theme', store.theme);
  localStorage.setItem('droryx-palette', store.palette);
  localStorage.setItem('droryx-density', store.density);
  localStorage.setItem('droryx-zoom', String(store.zoom));
}
