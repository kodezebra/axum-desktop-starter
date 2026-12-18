// Shared printable-report builder: opens a self-contained A4 print
// window (popup) with pro medical styling. The opener page is left
// untouched; printing is the browser's own dialog (Save as PDF works
// from there too).

export function escapeHtml(value: unknown): string {
  return String(value ?? '')
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;');
}

const LOGO_SVG = `<svg width="38" height="38" viewBox="0 0 64 64" fill="none" aria-hidden="true">
  <defs><linearGradient id="lg" x1="0" y1="0" x2="64" y2="64" gradientUnits="userSpaceOnUse">
    <stop offset="0" stop-color="#22304f"/><stop offset="1" stop-color="#0b1220"/>
  </linearGradient></defs>
  <rect width="64" height="64" rx="15" fill="url(#lg)"/>
  <path fill-rule="evenodd" clip-rule="evenodd" d="M20 13h11c10 0 17 8 17 19s-7 19-17 19H20V13Zm7 7v24h4c6 0 10-5 10-12s-4-12-10-12h-4Z" fill="#ffffff"/>
  <polyline points="5,32 19,32 24,21 30,43 35,32 59,32" stroke="#ff8a3d" stroke-width="4" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
</svg>`;

const CSS = `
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
  .letterhead { display: flex; align-items: center; gap: 12px; border-bottom: 3px solid #c75109; padding-bottom: 12px; }
  .letterhead .brand { font-size: 21px; font-weight: 800; letter-spacing: .2px; }
  .letterhead .brand .accent { color: #c75109; }
  .letterhead .sub { margin-left: auto; text-align: right; color: #52525b; font-size: 12px; }
  .doc-title { font-size: 19px; font-weight: 800; margin: 18px 0 2px; }
  .doc-sub { color: #52525b; margin: 0 0 14px; }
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
  .stamp { display: inline-block; border: 2px solid #067647; color: #067647; border-radius: 6px; padding: 2px 10px; font-weight: 800; letter-spacing: .08em; transform: rotate(-4deg); }
  .watermark { position: fixed; inset: 0; display: flex; align-items: center; justify-content: center; pointer-events: none; }
  .watermark span { transform: rotate(-28deg); font-size: 92px; font-weight: 800; letter-spacing: .04em; color: rgba(180, 35, 24, 0.07); }
  .footer { margin-top: 28px; border-top: 1px solid #d9d9de; padding-top: 10px; color: #71717a; font-size: 11px; display: flex; justify-content: space-between; gap: 16px; flex-wrap: wrap; }
`;

/** Document letterhead: logo + wordmark (Oryx in accent) + right-aligned context line. */
export function letterhead(rightLine: string): string {
  return `<div class="letterhead">${LOGO_SVG}
    <div><div class="brand">Dr <span class="accent">Oryx</span></div>
    <div class="muted" style="font-size:11px;">Clinic &middot; Laboratory &middot; Pharmacy</div></div>
    <div class="sub">${escapeHtml(rightLine)}</div>
  </div>`;
}

/** Label/value meta strip used under report titles. */
export function metaStrip(items: [string, string][]): string {
  const rows = items
    .filter(([, v]) => v.trim() !== '')
    .map(([k, v]) => `<div class="item"><span class="k">${escapeHtml(k)}</span><span class="v">${escapeHtml(v)}</span></div>`)
    .join('');
  return rows ? `<div class="meta">${rows}</div>` : '';
}

/**
 * Open a print popup for `bodyHtml` (inner content of `.sheet`).
 * Returns false when the popup was blocked. `watermark` renders a
 * fixed diagonal overlay (e.g. PRELIMINARY / UNPAID).
 */
export function openPrintWindow(title: string, bodyHtml: string, watermark?: string): boolean {
  const win = window.open('', '_blank', 'width=900,height=720');
  if (!win) return false;
  const wm = watermark ? `<div class="watermark" aria-hidden="true"><span>${escapeHtml(watermark)}</span></div>` : '';
  win.document.write(`<!doctype html><html lang="en"><head><meta charset="utf-8"><title>${escapeHtml(title)}</title><style>${CSS}</style></head><body>${wm}<div class="sheet">${bodyHtml}</div></body></html>`);
  win.document.close();
  win.focus();
  win.onafterprint = () => win.close();
  win.setTimeout(() => win.print(), 350);
  return true;
}
