// Shared printable-report builder: opens a self-contained A4 print
// window (popup) with pro medical styling. The opener page is left
// untouched; printing is the browser's own dialog (Save as PDF works
// from there too).
import { fmtDate, fmtDateOnly, getFacility, type FacilityProfile, type Patient } from './api';
import { patientAge } from './patientAge';

let facilityCache: FacilityProfile | null = null;

/** Facility identity for the letterhead, fetched once per page load. */
export async function loadFacility(): Promise<FacilityProfile | null> {
  if (facilityCache) return facilityCache;
  try {
    facilityCache = await getFacility();
    return facilityCache;
  } catch {
    return null;
  }
}

export function invalidateFacilityCache() {
  facilityCache = null;
}

export function escapeHtml(value: unknown): string {
  return String(value ?? '')
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;');
}

export type PrintPaper = 'a4' | 'a5' | 'thermal80' | 'thermal58';

export const PRINT_PAPERS: { value: PrintPaper; label: string }[] = [
  { value: 'a4', label: 'A4' },
  { value: 'a5', label: 'A5' },
  { value: 'thermal80', label: 'Thermal 80mm' },
  { value: 'thermal58', label: 'Thermal 58mm' },
];

export function normalizePaper(value: string | null | undefined): PrintPaper {
  return PRINT_PAPERS.some((p) => p.value === value) ? (value as PrintPaper) : 'a4';
}

function paperCss(paper: PrintPaper): string {
  switch (paper) {
    case 'a5':
      return `
  @page { size: A5; margin: 10mm; }
  @media screen { .sheet { max-width: 560px; padding: 28px 30px; } }
  body { font-size: 11.5px; }
  .letterhead .brand { font-size: 22px; }`;
    case 'thermal80':
      return `
  @page { size: 80mm auto; margin: 3mm; }
  @media screen { .sheet { max-width: 300px; padding: 18px 14px; } }
  body { font-size: 11px; }
  .sheet { max-width: 72mm; }
  .letterhead img.logo { height: 44px; }
  .letterhead .brand { font-size: 20px; }
  .letterhead { flex-wrap: wrap; }
  .letterhead .contacts .addr-full { display: none; }
  .letterhead .contacts .addr-city { display: inline; }
  .letterhead .contacts .reach-extra { display: none; }
  .a4-only { display: none; }
  .thermal-only { display: inline; }
  .col-qty, .col-unit { display: none; }
  .letterhead .sub { margin-left: 0; width: 100%; text-align: left; }
  .meta .item { min-width: 42%; }
  table.report th, table.report td { padding: 4px 5px; font-size: 10.5px; }
  .totals { width: 100%; }`;
    case 'thermal58':
      return `
  @page { size: 58mm auto; margin: 2mm; }
  @media screen { .sheet { max-width: 220px; padding: 12px 10px; } }
  body { font-size: 10px; }
  .sheet { max-width: 50mm; }
  .letterhead { flex-wrap: wrap; }
  .letterhead .contacts .addr-full { display: none; }
  .letterhead .contacts .addr-city { display: inline; }
  .letterhead .contacts .reach-extra { display: none; }
  .a4-only { display: none; }
  .thermal-only { display: inline; }
  .col-qty, .col-unit { display: none; }
  .letterhead .sub { margin-left: 0; width: 100%; text-align: left; }
  .letterhead img.logo { height: 36px; }
  .letterhead .brand { font-size: 19px; }
  .meta .item { min-width: 100%; }
  table.report th, table.report td { padding: 3px 4px; font-size: 9.5px; }
  .totals { width: 100%; }`;
    default:
      return '';
  }
}

const LOGO_SVG = `<svg width="38" height="38" viewBox="0 0 64 64" fill="none" aria-hidden="true">
  <defs><linearGradient id="lg" x1="0" y1="0" x2="64" y2="64" gradientUnits="userSpaceOnUse">
    <stop offset="0" stop-color="#22304f"/><stop offset="1" stop-color="#0b1220"/>
  </linearGradient></defs>
  <rect width="64" height="64" rx="15" fill="url(#lg)"/>
  <path fill-rule="evenodd" clip-rule="evenodd" d="M20 13h11c10 0 17 8 17 19s-7 19-17 19H20V13Zm7 7v24h4c6 0 10-5 10-12s-4-12-10-12h-4Z" fill="#ffffff"/>
  <polyline points="5,32 19,32 24,21 30,43 35,32 59,32" stroke="#ff8a3d" stroke-width="4" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
</svg>`;

function printCss(origin: string, paper: PrintPaper = 'a4'): string {
  // The popup is a fresh document: embed the bundled fonts explicitly
  // (absolute same-origin URLs) or print falls back to Arial/system fonts.
  const fontFace = `
  @font-face { font-family: 'Plus Jakarta Sans'; src: url('${origin}/fonts/PlusJakartaSans-Regular.ttf') format('truetype'); font-weight: 400; font-display: swap; }
  @font-face { font-family: 'Plus Jakarta Sans'; src: url('${origin}/fonts/PlusJakartaSans-Medium.ttf') format('truetype'); font-weight: 500; font-display: swap; }
  @font-face { font-family: 'Plus Jakarta Sans'; src: url('${origin}/fonts/PlusJakartaSans-SemiBold.ttf') format('truetype'); font-weight: 600; font-display: swap; }
  @font-face { font-family: 'IBM Plex Mono'; src: url('${origin}/fonts/IBMPlexMono-Regular.ttf') format('truetype'); font-weight: 400; font-display: swap; }
  @font-face { font-family: 'IBM Plex Mono'; src: url('${origin}/fonts/IBMPlexMono-Medium.ttf') format('truetype'); font-weight: 500; font-display: swap; }
  @font-face { font-family: 'IBM Plex Mono'; src: url('${origin}/fonts/IBMPlexMono-SemiBold.ttf') format('truetype'); font-weight: 600; font-display: swap; }
  `;
  return fontFace + `
  @page { size: A4; margin: 14mm; }
  * { box-sizing: border-box; }
  body { margin: 0; font-family: 'Plus Jakarta Sans', Arial, Helvetica, sans-serif; color: #16161a; font-size: 12.5px; line-height: 1.45; }
  @media screen {
    body { background: #e7e5e4; padding: 28px 16px; }
    .sheet { background: #fff; max-width: 794px; margin: 0 auto; padding: 40px 44px; box-shadow: 0 8px 32px rgba(0,0,0,.18); }
  }
  @media print {
    body { background: #fff; }
    .sheet { padding: 0; }
    .no-print { display: none !important; }
  }
  .letterhead { display: flex; align-items: center; gap: 14px; border-bottom: 3px solid #c75109; padding-bottom: 14px; }
  .letterhead img.logo { height: 54px; width: auto; max-width: 170px; object-fit: contain; }
  .letterhead .contacts { color: #3f3f46; font-size: 12.5px; font-weight: 600; line-height: 1.55; }
  .letterhead .contacts .addr-city { display: none; }
  .thermal-only { display: none; }
  .letterhead .brand { font-size: 26px; font-weight: 800; line-height: 1.15; letter-spacing: .2px; }
  .letterhead .brand .accent { color: #c75109; }
  .letterhead .sub { margin-left: auto; text-align: right; color: #3f3f46; font-size: 13px; font-weight: 600; font-family: 'IBM Plex Mono', ui-monospace, monospace; }
  .doc-title { font-size: 19px; font-weight: 800; margin: 18px 0 2px; }
  .doc-sub { color: #52525b; margin: 0 0 14px; font-family: 'IBM Plex Mono', ui-monospace, monospace; }
  .mono, .num, .totals { font-family: 'IBM Plex Mono', ui-monospace, monospace; }
  .meta { display: flex; flex-wrap: wrap; gap: 6px 28px; border: 1px solid #d9d9de; border-radius: 8px; padding: 10px 14px; margin-bottom: 16px; background: #fafafa; }
  .meta .item { min-width: 150px; }
  .meta .k { display: block; font-size: 10px; font-weight: 700; text-transform: uppercase; letter-spacing: .06em; color: #71717a; }
  .meta .v { font-weight: 600; }
  h3.section { font-size: 12px; font-weight: 800; text-transform: uppercase; letter-spacing: .07em; color: #c75109; margin: 20px 0 8px; }
  table.report { width: 100%; border-collapse: collapse; }
  table.report th { text-align: left; font-size: 11px; text-transform: uppercase; letter-spacing: .05em; color: #3f3f46; background: #eef0f2; border: 1px solid #d4d4d8; padding: 7px 9px; }
  table.report td { border: 1px solid #d4d4d8; padding: 7px 9px; vertical-align: top; }
  table.report tr:nth-child(even) td { background: #fafafa; }
  .num { text-align: right; white-space: nowrap; }
  .muted { color: #52525b; }
  .flag-critical { color: #b42318; font-weight: 800; }
  .flag-abnormal { color: #b54708; font-weight: 700; }
  .totals { margin-left: auto; width: 280px; margin-top: 12px; }
  .totals .row { display: flex; justify-content: space-between; padding: 4px 2px; }
  .totals .grand { border-top: 2px solid #16161a; font-size: 15px; font-weight: 800; margin-top: 4px; padding-top: 8px; }
  .bill-group { margin-top: 14px; }
  .bill-group-head { display: flex; justify-content: space-between; align-items: baseline; gap: 12px; border-bottom: 1px solid #d9d9de; padding-bottom: 4px; margin-bottom: 6px; }
  .bill-group-title { font-size: 11px; font-weight: 800; text-transform: uppercase; letter-spacing: .06em; color: #3f3f46; }
  .bill-group-total { font-family: 'IBM Plex Mono', ui-monospace, monospace; font-weight: 700; }
  .sig { margin-top: 64px; text-align: right; }
  .sig .line { display: inline-block; min-width: 240px; border-top: 1px solid #16161a; padding-top: 8px; font-weight: 600; }
  tr.row-critical td { background: #fdecea; }
  tr.row-abnormal td { background: #fef6e5; }
  .stamp { display: inline-block; border: 2px solid #067647; color: #067647; border-radius: 6px; padding: 2px 10px; font-weight: 800; letter-spacing: .08em; transform: rotate(-4deg); }
  .watermark { position: fixed; inset: 0; display: flex; align-items: center; justify-content: center; pointer-events: none; }
  .watermark span { transform: rotate(-28deg); font-size: 92px; font-weight: 800; letter-spacing: .04em; color: rgba(180, 35, 24, 0.07); }
  ${paperCss(paper)}
  .footer { margin-top: 28px; border-top: 1px solid #d9d9de; padding-top: 10px; color: #71717a; font-size: 11px; display: flex; justify-content: space-between; gap: 16px; flex-wrap: wrap; }
`;
}

/** Full address line for letterheads: street/area with the city
 * appended once (the city alone is what thermal paper prints). */
export function facilityAddressLine(address: string, city: string): string {
  const a = address.trim();
  const c = city.trim();
  if (!a) return c;
  if (!c || a.toLowerCase().includes(c.toLowerCase())) return a;
  return `${a}, ${c}`;
}

/**
 * Document letterhead: facility logo (uploaded or default mark) +
 * facility name + contact lines (only non-empty fields) + the
 * right-aligned context line (document number). Falls back to the
 * built-in Dr Oryx branding when no facility profile is configured.
 */
export function letterhead(rightLine: string, facility?: FacilityProfile | null): string {
  const name = facility?.name.trim() ? facility.name : '';
  const brand = name
    ? escapeHtml(name)
    : `Dr <span class="accent">Oryx</span>`;
  const logo = facility?.logo_data_url
    ? `<img class="logo" src="${escapeHtml(facility.logo_data_url)}" alt="" />`
    : LOGO_SVG;
  const contactLines: string[] = [];
  const fullAddress = facilityAddressLine(facility?.address ?? '', facility?.city ?? '');
  const shortAddress = facility?.city.trim() || facility?.address.trim() || '';
  // Full address on A4/A5; thermal paper swaps it for the city alone
  // (paperCss toggles .addr-full/.addr-city). Empty city falls back to
  // the address so old profiles still print something.
  if (fullAddress) {
    contactLines.push(
      `<span class="addr-full">${escapeHtml(fullAddress)}</span>` +
        `<span class="addr-city">${escapeHtml(shortAddress)}</span>`,
    );
  }
  const reach: string[] = [];
  if (facility?.phone.trim()) reach.push(escapeHtml(facility.phone.trim()));
  const extras = [facility?.email, facility?.website]
    .map((v) => v?.trim())
    .filter(Boolean)
    .map(escapeHtml);
  // Email/website are hidden on thermal paper (city · phone only).
  if (extras.length) reach.push(`<span class="reach-extra">${extras.join(' &middot; ')}</span>`);
  if (reach.length) contactLines.push(reach.join(' &middot; '));
  if (!contactLines.length) contactLines.push('Clinic &middot; Laboratory &middot; Pharmacy');
  return `<div class="letterhead">${logo}
    <div><div class="brand">${brand}</div>
    <div class="contacts">${contactLines.join('<br/>')}</div></div>
    <div class="sub">${escapeHtml(rightLine)}</div>
  </div>`;
}

/** Long date on A4/A5, compact d/m/yyyy on thermal paper. Returns
 * pre-built HTML (the two variants toggle via .a4-only/.thermal-only). */
export function paperDate(iso: string | null | undefined): string {
  if (!iso?.trim()) return '';
  const raw = iso.trim();
  const dateOnly = /^\d{4}-\d{2}-\d{2}$/.test(raw);
  let year: number;
  let month: number;
  let day: number;
  if (dateOnly) {
    [year, month, day] = raw.split('-').map(Number);
  } else {
    const d = new Date(raw);
    if (Number.isNaN(d.getTime())) return escapeHtml(raw);
    year = d.getFullYear();
    month = d.getMonth() + 1;
    day = d.getDate();
  }
  const long = dateOnly ? fmtDateOnly(raw) : fmtDate(raw);
  return `<span class="a4-only">${escapeHtml(long)}</span><span class="thermal-only">${day}/${month}/${year}</span>`;
}

/** Meta strip value: plain text (escaped) or pre-built HTML. */
export type MetaValue = string | { html: string };

/** Label/value meta strip used under report titles. The optional
 * fourth element marks a row as A4-only (hidden on thermal paper). */
export function metaStrip(items: [string, MetaValue, boolean?, boolean?][]): string {
  const rows = items
    .filter(([, v]) => (typeof v === 'string' ? v.trim() !== '' : v.html !== ''))
    .map(([k, v, mono, a4Only]) => {
      const value = typeof v === 'string' ? escapeHtml(v) : v.html;
      return `<div class="item${a4Only ? ' a4-only' : ''}"><span class="k">${escapeHtml(k)}</span><span class="v${mono ? ' mono' : ''}">${value}</span></div>`;
    })
    .join('');
  return rows ? `<div class="meta">${rows}</div>` : '';
}

/** Minimal prescription shape the slip needs (real views and the
 * just-sent basket both satisfy it). */
export interface PrescriptionPrintData {
  prescription_number: string;
  created_at: string;
  prescribed_by_name: string | null;
  patient_number: string;
  patient_name: string;
  /** Full record when available, for age/sex/phone on the slip. */
  patient?: Patient | null;
  allergies: string | null;
  encounter_number: string;
  items: {
    medicine_id: string;
    dose: string;
    route: string;
    frequency: string;
    duration: string;
    quantity: number;
    quantity_dispensed: number;
    instructions: string | null;
    /** Frozen at prescribing time; preferred over the live catalogue name. */
    medicine_name_snapshot?: string | null;
  }[];
}

/** Patient-carried prescription slip (Practo-style): letterhead,
 * patient/allergy banner, numbered medicine lines with directions,
 * advice from the signed note plan, prescriber signature line. */
export function prescriptionBody(args: {
  rx: PrescriptionPrintData;
  medicineName: (id: string) => string;
  diagnoses: string[];
  advice: string | null;
  facility: FacilityProfile | null;
}): string {
  const { rx, medicineName, diagnoses, advice, facility } = args;
  const cell = (v: string | null | undefined) => (v?.trim() ? escapeHtml(v) : '—');
  const rows = rx.items
    .map((it, i) => {
      return `<tr><td>${i + 1}</td><td><strong>${escapeHtml(it.medicine_name_snapshot ?? medicineName(it.medicine_id))}</strong>${it.instructions ? `<span class="muted block">${escapeHtml(it.instructions)}</span>` : ''}</td><td>${cell(it.dose)}</td><td>${cell(it.frequency)}</td><td>${cell(it.duration)}</td><td>${cell(it.route)}</td><td class="num">${it.quantity}</td></tr>`;
    })
    .join('');
  return (
    letterhead(`Prescription ${rx.prescription_number}`, facility) +
    `<div class="doc-title">Prescription</div>` +
    `<p class="doc-sub"><span class="a4-only">${escapeHtml(rx.prescription_number)} · </span>${paperDate(rx.created_at)}</p>` +
    metaStrip([
      ['Patient', rx.patient_name],
      ['Age / Sex', [patientAge(rx.patient?.date_of_birth, rx.patient?.dob_estimated), rx.patient?.sex].filter(Boolean).join(' · ')],
      ['Phone', rx.patient?.phone ?? ''],
      ['Address', rx.patient?.address ?? ''],
      ['Encounter', rx.encounter_number, true, true],
    ]) +
    (rx.allergies
      ? `<p style="border:1px solid #b42318;border-radius:8px;padding:8px 10px;color:#b42318;font-weight:700;">Allergy: ${escapeHtml(rx.allergies)} — check before dispensing</p>`
      : '') +
    (diagnoses.length ? `<p><strong>Diagnosis:</strong> ${escapeHtml(diagnoses.join(', '))}</p>` : '') +
    `<h3 class="section">Medicines</h3>` +
    `<table class="report"><thead><tr><th>#</th><th>Medicine</th><th>Dose</th><th>Freq</th><th>Duration</th><th>Route</th><th class="num">Qty</th></tr></thead><tbody>${rows}</tbody></table>` +
    (advice?.trim() ? `<h3 class="section">Advice</h3><p>${escapeHtml(advice.trim()).replaceAll('\n', '<br/>')}</p>` : '') +
    `<div class="sig"><div class="line">${rx.prescribed_by_name ? escapeHtml(rx.prescribed_by_name) : '&nbsp;'}</div><div class="muted">Prescriber signature</div></div>` +
    `<div class="footer"><span>Please bring this prescription to the pharmacy.</span></div>`
  );
}

/** Render one clinical note as a printable A4 body (letterhead + headed sections). */
export function clinicalNoteBody(args: {
  patient: Patient | null;
  encounterNumber: string;
  note: {
    chief_complaint?: string;
    hpi?: string;
    ros?: string;
    exam_general?: string;
    exam_local?: string;
    assessment?: string;
    plan?: string;
    subjective?: string;
    objective?: string;
    created_at: string;
    status: string;
  };
  diagnoses: string[];
  clinicianName?: string | null;
  facility?: FacilityProfile | null;
}): string {
  const { patient, encounterNumber, note, diagnoses, clinicianName, facility } = args;
  const section = (label: string, value: string | undefined | null) => {
    const v = (value ?? '').trim();
    if (!v) return '';
    return `<h3 class="section">${escapeHtml(label)}</h3><p>${escapeHtml(v).replaceAll('\n', '<br/>')}</p>`;
  };
  const hasStructured = [note.chief_complaint, note.hpi, note.ros, note.exam_general, note.exam_local].some((v) => (v ?? '').trim());
  const history = hasStructured
    ? section("Pt's complaints (Chief complaint)", note.chief_complaint) +
      section('History of presenting complaints (HPI)', note.hpi) +
      section('Review of systems (ROS)', note.ros)
    : section('History / complaints', note.subjective);
  const examGeneral = section('General examination', note.exam_general);
  const examLocal = section('Local examination', note.exam_local);
  const exam = hasStructured
    ? (examGeneral || examLocal ? `<h3 class="section">On examination</h3>${examGeneral}${examLocal}` : '')
    : section('Examination / findings', note.objective);
  const diag = diagnoses.length
    ? `<h3 class="section">Diagnosis</h3><ul style="margin:4px 0 0 18px;padding:0;">${diagnoses.map((d) => `<li>${escapeHtml(d)}</li>`).join('')}</ul>`
    : '';
  const impression = section('Clinical impression / notes', note.assessment);
  const plan = section('Plan (start treatment)', note.plan);
  const sig = clinicianName?.trim()
    ? `<div class="sig"><div class="line">${escapeHtml(clinicianName)}</div><div class="muted">Clinician</div></div>`
    : '';
  return (
    letterhead(`Encounter ${encounterNumber}`, facility) +
    `<div class="doc-title">Clinical Note</div>` +
    `<p class="doc-sub">${paperDate(note.created_at)}${note.status === 'SIGNED' ? ' · Signed' : ' · Draft'}</p>` +
    metaStrip([
      ['Patient', [patient?.first_name, patient?.last_name].filter(Boolean).join(' ') || '—'],
      ['Age / Sex', [patientAge(patient?.date_of_birth, patient?.dob_estimated), patient?.sex].filter(Boolean).join(' · ')],
      ['Phone', patient?.phone ?? ''],
      ['Address', patient?.address ?? ''],
      ['Encounter', encounterNumber, true, true],
    ]) +
    history +
    exam +
    diag +
    impression +
    plan +
    sig +
    `<div class="footer"><span>Clinical record — ${escapeHtml(encounterNumber)}</span></div>`
  );
}

/** Build a complete self-contained printable document (head + styles + sheet). */
export function buildPrintDocument(
  title: string,
  bodyHtml: string,
  watermark: string | undefined,
  paper: PrintPaper,
): string {
  const wm = watermark ? `<div class="watermark" aria-hidden="true"><span>${escapeHtml(watermark)}</span></div>` : '';
  return `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>${escapeHtml(title)}</title><style>${printCss(window.location.origin, paper)}</style></head><body>${wm}<div class="sheet">${bodyHtml}</div></body></html>`;
}

/** Wait for a print document's images and fonts, then print its window. */
export async function printDocumentWindow(win: Window): Promise<void> {
  const images = Array.from(win.document.images);
  await Promise.all([
    ...images.map((img) => (img.complete ? Promise.resolve() : img.decode().catch(() => undefined))),
    win.document.fonts.ready.catch(() => undefined),
  ]).catch(() => undefined);
  win.print();
}
