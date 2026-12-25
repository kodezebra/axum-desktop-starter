import { expect, test, type Page } from '@playwright/test';

async function api(page: Page, method: string, path: string, body?: unknown) {
  const res = await page.request.fetch(path, {
    method,
    data: body === undefined ? undefined : JSON.stringify(body),
    headers: body === undefined ? {} : { 'Content-Type': 'application/json', 'idempotency-key': crypto.randomUUID() },
  });
  if (!res.ok()) throw new Error(`${method} ${path} -> ${res.status()}: ${await res.text()}`);
  return res.json();
}

// Runs after smoke.spec.ts (shared throwaway DB): verifies Phase 2's
// live worklist rows in the shell's second pane open the right detail.
test('live worklist: queue, pharmacy and lab click-through', async ({ page }) => {
  await page.goto('/');
  await page.setDefaultTimeout(20_000);
  if (await page.getByRole('heading', { name: 'Create the administrator' }).isVisible().catch(() => false)) {
    await page.locator('#ap-administrator-username').fill('e2eadmin');
    await page.locator('#ap-password-8-characters').fill('e2epass123');
    await page.getByRole('button', { name: 'Create administrator' }).click();
  } else {
    await expect(page.getByRole('heading', { name: 'Welcome back' })).toBeVisible({ timeout: 60_000 });
    await page.locator('#ap-username').fill('e2eadmin');
    await page.locator('#ap-field').fill('e2epass123');
    await page.getByRole('button', { name: 'Sign in' }).click();
  }
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible({ timeout: 60_000 });

  // Seed one fictional patient with an allergy plus work in 3 stages.
  const patient = await api(page, 'POST', '/api/v1/patients', {
    first_name: 'Worklist', last_name: 'Demo', sex: 'F',
    date_of_birth: '1990-06-01', dob_estimated: false,
    phone: null, address: null, next_of_kin: null, next_of_kin_phone: null,
    allergies: 'Penicillin', blood_group: null, chronic_conditions: null,
    billing_account_id: null,
  });
  const queue = await api(page, 'POST', '/api/v1/queue', {
    patient_id: patient.id, appointment_id: null, department: 'General', priority: 'NORMAL',
  });
  const encounter = await api(page, 'POST', `/api/v1/queue/${queue.id}/start`, {});
  const med = await api(page, 'POST', '/api/v1/medicines', {
    code: 'WL-PARA', name: 'Worklist Paracetamol', generic_name: 'Paracetamol',
    strength: '500mg', dosage_form: 'Tablet', unit: 'tablet', selling_price: 1000,
    track_expiry: true,
  });
  await api(page, 'POST', '/api/v1/stock-receipts', {
    reference: 'WL-DN1', supplier: 'Demo Supplier',
    lines: [{
      medicine_id: med.id, batch_number: 'WL-B1', auto_batch_number: false,
      expiry_date: '2028-01-01', no_expiry_on_pack: false,
      purchase_price: 500, selling_price: 1000, quantity: 20,
    }],
  });
  await api(page, 'POST', `/api/v1/encounters/${encounter.id}/prescriptions`, {
    items: [{
      medicine_id: med.id, dose: '500mg', route: 'oral',
      frequency: 'twice daily', duration: '2 days', quantity: 4, instructions: '',
    }],
  });
  const lab = await api(page, 'POST', '/api/v1/lab-tests', {
    display_name: 'Worklist Malaria Test', category: 'Hematology', specimen_type: 'Blood',
    tube_type: 'EDTA - Purple Top', unit: 'parasites/uL', ref_low: null, ref_high: null,
    ref_text: null, critical_low: null, critical_high: null, price_ugx: 3000,
    value_type: 'TEXT', allowed_values: [], normal_values: [], plain_explanation: null,
    quick_comments: [], component_ids: [], synonyms: null, loinc_code: null,
  });
  await api(page, 'POST', '/api/v1/lab-orders', {
    patient_id: patient.id, encounter_id: encounter.id,
    test_ids: [lab.id], priority: 'ROUTINE', reason: 'Worklist demo',
  });

  // Front desk rail -> live queue row opens triage for that patient.
  await page.getByRole('button', { name: 'Front desk', exact: true }).click();
  const worklist = page.getByRole('region', { name: 'Live worklist' });
  await expect(worklist.getByText('Worklist Demo').first()).toBeVisible();
  await worklist.getByRole('button', { name: /Worklist Demo/ }).first().click();
  await expect(page.getByRole('heading', { name: /Worklist Demo/ })).toBeVisible();

  // Clinical rail -> Rx + Lab rows; clicking Rx opens dispensing detail.
  await page.getByRole('button', { name: 'Clinical', exact: true }).click();
  await expect(worklist.getByRole('button', { name: /Worklist Demo/ })).toHaveCount(2);
  // Urgent / Allergy chip keeps just the allergy-flagged Rx row.
  await page.getByRole('button', { name: 'Urgent / Allergy' }).click();
  await expect(worklist.getByRole('button', { name: /Worklist Demo/ })).toHaveCount(1);
  await worklist.getByRole('button', { name: /Worklist Demo/ }).first().click();
  await expect(page.getByText('check before dispensing')).toBeVisible();

  // Clicking the lab row opens the lab order detail.
  await page.getByRole('button', { name: 'Urgent / Allergy' }).click();
  await worklist.getByRole('button', { name: /Lab ·/ }).first().click();
  await expect(page.getByText('Worklist Malaria Test').first()).toBeVisible();
});
