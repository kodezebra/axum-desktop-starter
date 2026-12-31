import { expect, test, type Page } from '@playwright/test';
import { mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

// Captures the screenshots used by the in-app help guide
// (web/src/lib/helpContent.ts). Runs only on demand against the
// throwaway e2e stack (fresh DB per playwright.config.ts), seeded with
// fictional demo data through the public API — never real clinic data:
//
//   CAPTURE_HELP=1 bunx playwright test e2e/help-screenshots.spec.ts
//
// Output: web/src/assets/help/<key>.jpg (1440px JPEGs, lazy-loaded).
const OUT_DIR = join(dirname(fileURLToPath(import.meta.url)), '..', 'src', 'assets', 'help');

async function shot(page: Page, name: string) {
  await page.waitForTimeout(700);
  await page.screenshot({ path: join(OUT_DIR, `${name}.jpg`), type: 'jpeg', quality: 82 });
}

async function api(page: Page, method: string, path: string, body?: unknown) {
  const res = await page.request.fetch(path, {
    method,
    data: body === undefined ? undefined : JSON.stringify(body),
    headers: body === undefined ? {} : { 'Content-Type': 'application/json', 'idempotency-key': crypto.randomUUID() },
  });
  if (!res.ok()) throw new Error(`${method} ${path} -> ${res.status()}: ${await res.text()}`);
  return res.json();
}

test('capture help screenshots with demo data', async ({ page }) => {
  test.skip(process.env.CAPTURE_HELP !== '1', 'set CAPTURE_HELP=1 to capture help screenshots');
  test.setTimeout(300_000);
  mkdirSync(OUT_DIR, { recursive: true });
  await page.setViewportSize({ width: 1440, height: 900 });

  // Bootstrap the throwaway admin (fresh DB per run, see config).
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'Create the administrator' })).toBeVisible();
  await page.locator('#ap-administrator-username').fill('e2eadmin');
  await page.locator('#ap-password-8-characters').fill('e2epass123');
  await page.getByRole('button', { name: 'Create administrator' }).click();
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible({ timeout: 60_000 });
  page.setDefaultTimeout(15_000);

  // Seed one fictional patient (with a recorded allergy, so the allergy
  // flags show in screenshots) and put her in today's queue.
  const patient = await api(page, 'POST', '/api/v1/patients', {
    first_name: 'Amina',
    middle_name: null,
    last_name: 'Demo',
    sex: 'F',
    date_of_birth: '1994-03-12',
    dob_estimated: false,
    phone: '0700000001',
    address: 'Demo Village',
    next_of_kin: 'Demo Kin',
    next_of_kin_phone: '0700000002',
    allergies: 'Penicillin',
    blood_group: 'O+',
    chronic_conditions: null,
    billing_account_id: null,
  });
  await api(page, 'POST', '/api/v1/queue', {
    patient_id: patient.id,
    appointment_id: null,
    department: 'General',
    priority: 'NORMAL',
  });

  // Patients list (search narrows to the demo patient).
  await page.getByRole('button', { name: 'Front desk', exact: true }).click();
  await page.getByRole('button', { name: 'Patients' }).first().click();
  await page.getByPlaceholder('Search name or patient number (e.g. PT-000124)…').fill('Demo');
  await expect(page.locator('table').getByText('Demo').first()).toBeVisible();
  await shot(page, 'patients');

  // Queue with the demo walk-in waiting.
  await page.getByRole('button', { name: 'Queue', exact: true }).click();
  await expect(page.getByRole('heading', { name: "Today's queue" })).toBeVisible();
  await expect(page.getByText('Amina').first()).toBeVisible();
  await shot(page, 'queue');

  // Start the encounter from the queue and write a short demo SOAP note.
  // The queue row opens the triage detail, which holds Start encounter.
  await page.getByRole('button', { name: /Amina Demo/ }).first().click();
  await expect(page.getByRole('dialog').getByRole('button', { name: 'Start encounter' })).toBeVisible();
  await page.getByRole('dialog').getByRole('button', { name: 'Start encounter' }).click();
  // Subjective/Objective render collapsed; Assessment + Plan are the
  // visible note fields on this path. Fill those, then sign.
  await expect(page.getByRole('textbox', { name: 'Assessment', exact: true })).toBeVisible();
  await page.getByRole('textbox', { name: 'Assessment', exact: true }).fill('Likely malaria — demo assessment for screenshots.');
  await page.getByRole('textbox', { name: 'Plan', exact: true }).fill('Malaria test today, paracetamol, return if fever persists. Demo plan.');
  await page.getByRole('button', { name: 'Sign note' }).click().catch(() => undefined);
  await page.waitForTimeout(1200);
  await shot(page, 'consultation');

  const encounters = await api(page, 'GET', `/api/v1/patients/${patient.id}/encounters`);
  const encounterId = encounters[0].id as string;

  // Pharmacy stock + a pending prescription for the demo encounter.
  const medicine = await api(page, 'POST', '/api/v1/medicines', {
    code: 'DEMO-PARA',
    name: 'Paracetamol Demo',
    generic_name: 'Paracetamol',
    strength: '500mg',
    dosage_form: 'Tablet',
    unit: 'tablet',
    selling_price: 2000,
    track_expiry: true,
  });
  await api(page, 'POST', '/api/v1/stock-receipts', {
    reference: 'DEMO-DN1',
    supplier: 'Demo Supplier',
    lines: [{
      medicine_id: medicine.id,
      batch_number: 'DEMO-B1',
      auto_batch_number: false,
      expiry_date: '2027-12-31',
      no_expiry_on_pack: false,
      purchase_price: 1200,
      selling_price: 2000,
      quantity: 100,
    }],
  });
  await api(page, 'POST', `/api/v1/encounters/${encounterId}/prescriptions`, {
    items: [{
      medicine_id: medicine.id,
      dose: '500mg',
      route: 'oral',
      frequency: 'twice daily',
      duration: '3 days',
      quantity: 6,
      instructions: 'After food',
    }],
  });

  // A lab order and a part-paid invoice for the same encounter.
  // Fresh installs start with the working catalogues disabled, so
  // create one demo lab test instead of ordering a seeded inactive one.
  const demoTest = await api(page, 'POST', '/api/v1/lab-tests', {
    display_name: 'Demo Malaria Test',
    category: 'Hematology',
    specimen_type: 'Blood',
    tube_type: 'EDTA - Purple Top',
    unit: 'parasites/uL',
    ref_low: null,
    ref_high: null,
    ref_text: null,
    critical_low: null,
    critical_high: null,
    price_ugx: 5000,
    value_type: 'NUMERIC',
    allowed_values: [],
    normal_values: [],
    plain_explanation: 'Demo test created for help screenshots.',
    quick_comments: [],
    component_ids: [],
    synonyms: null,
    loinc_code: null,
  });
  const testId = demoTest.id as string;
  expect(testId, 'demo lab test id').toBeTruthy();
  await api(page, 'POST', '/api/v1/lab-orders', {
    patient_id: patient.id,
    encounter_id: encounterId,
    test_ids: [testId],
    priority: 'ROUTINE',
    reason: 'Demo — help screenshot',
  });
  const ensured = await api(page, 'POST', `/api/v1/encounters/${encounterId}/invoice`, {});
  const invoiceId = (ensured.invoice?.id ?? ensured.id) as string;
  await api(page, 'POST', `/api/v1/invoices/${invoiceId}/payments`, {
    amount: 5000,
    payment_method: 'CASH',
    reference_number: null,
  });

  const railGroupFor: Record<string, string> = {
    Patients: 'Front desk', Queue: 'Front desk',
    Pharmacy: 'Clinical', 'Laboratory & Imaging': 'Clinical', 'Reference Library': 'Clinical',
    'Billing & Finance': 'Finance', Accounts: 'Finance', Payroll: 'Finance',
    Staff: 'Administration', Users: 'Administration', Network: 'Administration', Settings: 'Administration',
  };
  const nav = async (sidebarLabel: string, heading: string) => {
    const group = railGroupFor[sidebarLabel];
    if (group) await page.getByRole('button', { name: group, exact: true }).click();
    await page.getByRole('button', { name: sidebarLabel, exact: true }).first().click();
    await expect(page.getByRole('heading', { level: 1, name: heading })).toBeVisible();
  };

  // Dashboard now has live counts (waiting/in-consultation/pending items).
  await nav('Overview', 'Overview');
  await expect(page.getByRole('heading', { name: 'Exceptions' })).toBeVisible();
  await shot(page, 'dashboard');

  // Pharmacy: pending demo prescription (open it to show dispensing).
  await nav('Pharmacy', 'Pharmacy');
  await expect(page.getByRole('heading', { name: 'Pending prescriptions' })).toBeVisible();
  // Scope to main content: the pinned patient chip in the header jumps
  // to Consultation if clicked instead of opening the prescription.
  await expect(page.locator('#main-content').getByText('Amina Demo').first()).toBeVisible();
  await page.locator('#main-content').getByText('Amina Demo').first().click().catch(() => undefined);
  await shot(page, 'pharmacy');

  // Laboratory worklist with the demo order — wait for data, not Loading.
  await nav('Laboratory & Imaging', 'Laboratory & Imaging');
  await expect(page.getByRole('heading', { name: 'Orders worklist' })).toBeVisible();
  await shot(page, 'laboratory');

  // Billing: show paid invoices too, then open the demo invoice detail.
  await nav('Billing & Finance', 'Billing & Finance');
  await page.getByRole('button', { name: 'All', exact: true }).click();
  await expect(page.locator('tr', { hasText: 'Demo' }).first()).toBeVisible();
  await page.locator('tr', { hasText: 'Demo' }).first().click();
  await expect(page.getByRole('button', { name: 'Print receipt' })).toBeVisible();
  await shot(page, 'billing');

  // References: "All standard" shows the 970 built-in entries.
  await nav('Reference Library', 'Reference Library');
  await page.getByRole('button', { name: 'All standard' }).click();
  await expect(page.locator('table tbody tr').first()).toBeVisible();
  await shot(page, 'references');

  // Remaining workspaces.
  await nav('Users', 'Users');
  await shot(page, 'users');
  await nav('Network', 'Network');
  await shot(page, 'network');
  await nav('Settings', 'Settings');
  await shot(page, 'settings');

  // Help itself (header button), then sign out for the sign-in shot.
  await page.getByRole('button', { name: 'Help and user manual' }).click();
  await expect(page.getByRole('heading', { name: 'Help & user manual' })).toBeVisible();
  await shot(page, 'help-home');

  await page.getByRole('button', { name: /Account menu for/ }).click();
  await page.getByRole('menuitem', { name: 'Log out' }).click();
  await expect(page.getByRole('heading', { name: 'Welcome back' })).toBeVisible();
  await shot(page, 'login');
});
