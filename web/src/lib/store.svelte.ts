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
  | 'references'
  | 'network'
  | 'settings'
  | 'help';

/** Fixed role -> workspace matrix; mirrors server `role_can`. */
export function roleCan(role: string | undefined, area: string): boolean {
  if (!role) return false;
  if (role === 'ADMIN') return true;
  switch (role) {
    case 'RECEPTION':
      return ['patients', 'queue', 'billing'].includes(area);
    case 'CLINICIAN':
      return ['patients', 'queue', 'consultation', 'laboratory', 'references'].includes(area);
    case 'NURSE':
      return ['queue', 'consultation'].includes(area);
    case 'PHARMACY':
      return ['patients', 'pharmacy', 'references'].includes(area);
    case 'BILLING':
      return ['patients', 'billing', 'accounts'].includes(area);
    case 'LABORATORY':
      return ['patients', 'laboratory', 'references'].includes(area);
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
  /** Current help article slug ('' = help home). Synced to /help/<slug>. */
  helpSlug: '',
  /** Help opened before sign-in (e.g. direct /help visit or the
   *  sign-in screen's help link). Cleared on sign-in / leaving help. */
  publicHelp: false,
  patient: null as Patient | null,
  encounterId: '',
  billingInvoiceId: '',
  /** Open the Add walk-in dialog when arriving in Queue from Patients. */
  walkinOpen: false,
  /** Selected item from the shell's live worklist panes. */
  selectedQueueId: '',
  selectedPrescriptionId: '',
  selectedLabOrderId: '',
  online: true,
  toasts: [] as ToastMsg[],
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

/** Path for a help article ('' = help home). The server already
 *  serves the SPA shell for any non-API path, so /help/<slug> needs
 *  no server route — App.svelte reads it back on boot/popstate. */
export function helpPath(slug: string): string {
  return slug ? `/help/${slug}` : '/help';
}

export function go(screen: Screen, slug?: string) {
  store.screen = screen;
  if (screen === 'help') {
    store.helpSlug = slug ?? '';
    const path = helpPath(store.helpSlug);
    if (location.pathname !== path) history.pushState(null, '', path);
  } else {
    store.publicHelp = false;
    if (location.pathname.startsWith('/help')) history.pushState(null, '', '/');
  }
}

export function goHelp(slug: string) {
  go('help', slug);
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
