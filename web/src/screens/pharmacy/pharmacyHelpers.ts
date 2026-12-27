// Shared expiry month/year entry for Receive Stock and Quick
// Restock: most packs print month/year only, and the recorded
// date is the last day of that month.

export const EXP_MONTHS = ['01', '02', '03', '04', '05', '06', '07', '08', '09', '10', '11', '12'].map((v, i) => ({
  value: v,
  label: ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'][i],
}));

export const EXP_YEARS = Array.from({ length: 11 }, (_, i) => {
  const y = String(new Date().getFullYear() + i);
  return { value: y, label: y };
});

/** `YYYY-MM-DD` last day of the picked month, or '' while incomplete. */
export function expiryDateFromMonthYear(month: string, year: string): string {
  if (!month || !year) return '';
  const lastDay = new Date(Number(year), Number(month), 0).getDate();
  return `${year}-${month}-${String(lastDay).padStart(2, '0')}`;
}

/** Month/year parts of a stored ISO date (for editing staged lines). */
export function monthYearFromDate(date: string | null | undefined): { month: string; year: string } {
  if (!date) return { month: '', year: '' };
  return { month: date.slice(5, 7), year: date.slice(0, 4) };
}
