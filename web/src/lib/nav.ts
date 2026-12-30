import {
  Activity, BookOpen, Building2, FlaskConical, IdCard, KeyRound, LayoutGrid,
  ListOrdered, Network, Pill, Receipt, Settings, Stethoscope, Users, Wallet,
} from '@lucide/svelte';
import type { Screen } from './store.svelte';

export interface NavItem {
  screen: Screen;
  label: string;
  icon: typeof Activity;
  area?: string;
  group: string;
  /** Short plain-language description shown in the secondary pane. */
  blurb: string;
}

export const NAV: NavItem[] = [
  { screen: 'dashboard', label: 'Overview', icon: LayoutGrid, group: '', blurb: "Today's activity, queues and exceptions" },
  { screen: 'patients', label: 'Patients', icon: Users, area: 'patients', group: 'Front desk', blurb: 'Register patients and view records' },
  { screen: 'queue', label: 'Queue', icon: ListOrdered, area: 'queue', group: 'Front desk', blurb: 'Appointments and the waiting queue' },
  { screen: 'consultation', label: 'Consultation', icon: Stethoscope, area: 'consultation', group: 'Clinical', blurb: 'Encounters, vitals, notes and orders' },
  { screen: 'pharmacy', label: 'Pharmacy', icon: Pill, area: 'pharmacy', group: 'Clinical', blurb: 'Prescriptions and dispensing' },
  { screen: 'laboratory', label: 'Laboratory & Imaging', icon: FlaskConical, area: 'laboratory', group: 'Clinical', blurb: 'Orders, samples and results' },
  { screen: 'references', label: 'Reference Library', icon: BookOpen, area: 'references', group: 'Clinical', blurb: 'Standard, facility and custom clinical references' },
  { screen: 'billing', label: 'Billing & Finance', icon: Receipt, area: 'billing', group: 'Finance', blurb: 'Invoices, payments and receipts' },
  { screen: 'accounts', label: 'Accounts', icon: Building2, area: 'accounts', group: 'Finance', blurb: 'Company accounts and balances' },
  { screen: 'payroll', label: 'Payroll', icon: Wallet, area: 'payroll', group: 'Finance', blurb: 'Payroll runs and previews' },
  { screen: 'staff', label: 'Staff', icon: IdCard, area: 'staff', group: 'Administration', blurb: 'Staff records' },
  { screen: 'users', label: 'Users', icon: KeyRound, area: 'users', group: 'Administration', blurb: 'Application users and access' },
  { screen: 'network', label: 'Network', icon: Network, group: 'Administration', blurb: 'Host, diagnostics and service control' },
  { screen: 'settings', label: 'Settings', icon: Settings, group: 'Administration', blurb: 'Appearance, data and diagnostics' },
];

export const NAV_GROUPS = ['Front desk', 'Clinical', 'Finance', 'Administration'];

/** The screen a role reaches first when opening the app (one-click rail shortcut). */
export function primaryScreenForRole(role: string | undefined): Screen | undefined {
  switch (role) {
    case 'RECEPTION': return 'queue';
    case 'CLINICIAN':
    case 'NURSE': return 'consultation';
    case 'PHARMACY': return 'pharmacy';
    case 'BILLING': return 'billing';
    case 'LABORATORY': return 'laboratory';
    case 'ADMIN': return 'dashboard';
    default: return undefined;
  }
}

export const TITLES: Record<Screen, string> = {
  dashboard: 'Overview', patients: 'Patients', queue: 'Appointments & Queue',
  consultation: 'Consultation', pharmacy: 'Pharmacy', laboratory: 'Laboratory & Imaging',
  billing: 'Billing & Finance', accounts: 'Company Accounts', staff: 'Staff',
  payroll: 'Payroll', users: 'Users', references: 'Reference Library',
  network: 'Network', settings: 'Settings', help: 'Help & manual',
};

export const SUBTITLES: Record<Screen, string> = {
  dashboard: "Today's activity, queues and exceptions",
  patients: 'Register patients and view records',
  queue: 'Appointments and the waiting queue',
  consultation: 'Encounters, vitals, notes and orders',
  pharmacy: 'Prescriptions and dispensing',
  laboratory: 'Orders, samples and results',
  billing: 'Invoices, payments and receipts',
  accounts: 'Company accounts and balances',
  staff: 'Staff records',
  payroll: 'Payroll runs and previews',
  users: 'Application users and access',
  references: 'Standard, facility and custom clinical references',
  network: 'Host, diagnostics and service control',
  settings: 'Appearance, data and diagnostics',
  help: 'Guides for everyday tasks, plus the full manual',
};
