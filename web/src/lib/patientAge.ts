/** Compact age for screens and printed documents, calculated from the
 * date of birth whenever one is given (age is never stored): months
 * under 2 years, whole years after that. Returns '' when there is no
 * usable date. The `estimated` flag is accepted for call-site
 * compatibility but never shown — estimated and exact ages look alike. */
/** Whole months from a date of birth to `now` (null when unusable or in the future). */
export function ageMonthsFromDob(dateOfBirth: string | null | undefined, now: Date = new Date()): number | null {
  if (!dateOfBirth) return null;
  const [year, month, day] = dateOfBirth.slice(0, 10).split('-').map(Number);
  if (!year || !month || !day) return null;
  let months = (now.getFullYear() - year) * 12 + (now.getMonth() + 1 - month);
  if (now.getDate() < day) months -= 1;
  return months < 0 ? null : months;
}

export function patientAge(dateOfBirth: string | null | undefined, _estimated?: boolean): string {
  const months = ageMonthsFromDob(dateOfBirth);
  if (months == null) return '';
  return months < 24 ? `${months} mo` : `${Math.floor(months / 12)} yr`;
}
