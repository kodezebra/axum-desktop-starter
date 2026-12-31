// Formatting and id helpers.

// No shared client imports needed.

// ---- formatting helpers ----
export const ugx = (n: number) => `UGX ${n.toLocaleString()}`;
export const fmtDate = (iso: string | null | undefined) =>
  iso ? new Date(iso).toLocaleString([], { dateStyle: 'medium', timeStyle: 'short' }) : '—';
export const fmtDateOnly = (iso: string | null | undefined) =>
  iso ? new Date(iso).toLocaleDateString([], { dateStyle: 'medium' }) : '—';
export const uuid = () =>
  crypto.randomUUID?.() ??
  'xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx'.replace(/[xy]/g, (c) => {
    const r = (Math.random() * 16) | 0;
    return (c === 'x' ? r : (r & 0x3) | 0x8).toString(16);
  });
