// Overview dashboard summary.

import { request, V1 } from './core';

export interface DashboardSummary {
  waiting_today: number;
  in_progress_today: number;
  encounters_today: number;
  pending_prescriptions: number;
  pending_lab_orders: number;
  unpaid_invoices: number;
  outstanding_ugx: number;
  expiring_batches_30d: number;
  low_stock_medicines: number;
}

// ---- dashboard ----
export const dashboard = () => request<DashboardSummary>(`${V1}/dashboard`);
