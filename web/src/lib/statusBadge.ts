import type { BadgeVariant } from './components/ui/badge/index.js';

export type { BadgeVariant };

const OK = new Set(['PAID', 'DISPENSED', 'VERIFIED', 'SIGNED', 'ACTIVE', 'COMPLETED', 'TRIAGED']);
const WARN = new Set(['UNPAID', 'PARTIALLY_PAID', 'PENDING', 'PARTIALLY_DISPENSED', 'IN_PROGRESS', 'ORDERED', 'PRELIMINARY', 'H', 'L', 'A', 'HIGH', 'CALLED']);
const BAD = new Set(['OVERDUE', 'HH', 'LL', 'URGENT', 'EMERGENCY', 'CRITICAL_HIGH', 'CRITICAL_LOW']);

/** Central status-string → shadcn badge variant map (case-insensitive). */
export function badgeVariant(status: string): BadgeVariant {
	const s = status.trim().toUpperCase();
	if (OK.has(s)) return 'success';
	if (BAD.has(s)) return 'destructive';
	if (WARN.has(s)) return 'warning';
	return 'outline';
}
