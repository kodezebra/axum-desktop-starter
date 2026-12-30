/** Compact age for screens and printed documents, derived from the
 * date of birth (age is never stored): months under 2 years, whole
 * years after that, prefixed with "~" when the date was estimated
 * from a stated age. Returns '' when there is no usable date. */
export function patientAge(dateOfBirth: string | null | undefined, estimated?: boolean): string {
  if (!dateOfBirth) return '';
  const [year, month, day] = dateOfBirth.slice(0, 10).split('-').map(Number);
  if (!year || !month || !day) return '';
  const now = new Date();
  let months = (now.getFullYear() - year) * 12 + (now.getMonth() + 1 - month);
  if (now.getDate() < day) months -= 1;
  if (months < 0) return '';
  return `${estimated ? '~' : ''}${months < 24 ? `${months} mo` : `${Math.floor(months / 12)} yr`}`;
}
