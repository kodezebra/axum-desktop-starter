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

// Runs after smoke.spec.ts (shared throwaway DB): verifies the flow-audit
// fixes: inline queue cancel/no-show, Re-call, and clearable search boxes.
test('queue inline actions, re-call and clearable search', async ({ page }) => {
  await page.goto('/');
  await page.setDefaultTimeout(20_000);
  if (await page.getByRole('heading', { name: 'Create the administrator' }).isVisible().catch(() => false)) {
    await page.locator('#ap-administrator-username').fill('e2eadmin');
    await page.locator('#ap-password-8-characters').fill('e2epass123');
    await page.getByRole('button', { name: 'Create administrator' }).click();
  } else {
    await page.locator('#ap-username').fill('e2eadmin');
    await page.locator('#ap-field').fill('e2epass123');
    await page.getByRole('button', { name: 'Sign in' }).click();
  }
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible({ timeout: 60_000 });

  const p1 = await api(page, 'POST', '/api/v1/patients', {
    first_name: 'Queue', last_name: 'Actions', sex: 'M',
    date_of_birth: '1988-01-01', dob_estimated: false,
    phone: null, address: null, next_of_kin: null, next_of_kin_phone: null,
    allergies: null, blood_group: null, chronic_conditions: null,
    billing_account_id: null,
  });
  const p2 = await api(page, 'POST', '/api/v1/patients', {
    first_name: 'Recall', last_name: 'Actions', sex: 'F',
    date_of_birth: '1992-01-01', dob_estimated: false,
    phone: null, address: null, next_of_kin: null, next_of_kin_phone: null,
    allergies: null, blood_group: null, chronic_conditions: null,
    billing_account_id: null,
  });
  await api(page, 'POST', '/api/v1/queue', {
    patient_id: p1.id, appointment_id: null, department: 'General', priority: 'NORMAL',
  });
  await api(page, 'POST', '/api/v1/queue', {
    patient_id: p2.id, appointment_id: null, department: 'General', priority: 'NORMAL',
  });

  await page.getByRole('button', { name: 'Front desk', exact: true }).click();
  await page.getByRole('button', { name: 'Queue', exact: true }).first().click();
  await expect(page.getByRole('heading', { name: "Today's queue" })).toBeVisible();

  // Secondary row actions live behind one overflow menu; Call stays primary.
  const row1 = page.locator('[aria-label="Today\'s queue"] > div', { hasText: 'Queue Actions' });
  await row1.getByRole('button', { name: 'More actions for Queue Actions' }).click();
  await expect(page.getByRole('menuitem', { name: 'Mark no-show' })).toBeVisible();
  await expect(page.getByRole('menuitem', { name: 'Cancel visit' })).toBeVisible();
  await page.getByRole('menuitem', { name: 'Mark no-show' }).click();
  await expect(page.getByText('Mark no-show for Queue Actions?')).toBeVisible();
  await page.getByRole('button', { name: 'Keep' }).click();
  await row1.getByRole('button', { name: 'More actions for Queue Actions' }).click();
  await page.getByRole('menuitem', { name: 'Mark no-show' }).click();
  await page.getByRole('button', { name: /Yes, mark no-show for Queue Actions/ }).click();
  await expect(row1).toHaveCount(0);

  // Call then Re-call from the row.
  const row2 = page.locator('[aria-label="Today\'s queue"] > div', { hasText: 'Recall Actions' });
  await row2.getByRole('button', { name: /^Call / }).click();
  await expect(row2.getByRole('button', { name: /^Re-call / })).toBeVisible();
  await row2.getByRole('button', { name: /^Re-call / }).click();
  await expect(page.getByText(/Called Recall Actions again/)).toBeVisible();

  // Clearable search box.
  const search = page.getByRole('textbox', { name: 'Search queue' });
  await search.fill('nobody-matches-this');
  await expect(page.getByText('No patients in this group.')).toBeVisible();
  await page.getByRole('button', { name: 'Clear queue search' }).click();
  await expect(search).toHaveValue('');
  await expect(row2).toBeVisible();
});

test('lab order cancel and queue priority/department edit', async ({ page }) => {
  await page.goto('/');
  await page.setDefaultTimeout(20_000);
  await page.locator('#ap-username').fill('e2eadmin');
  await page.locator('#ap-field').fill('e2epass123');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible({ timeout: 60_000 });

  const patient = await api(page, 'POST', '/api/v1/patients', {
    first_name: 'Polish', last_name: 'Demo', sex: 'F',
    date_of_birth: '1985-02-01', dob_estimated: false,
    phone: null, address: null, next_of_kin: null, next_of_kin_phone: null,
    allergies: null, blood_group: null, chronic_conditions: null,
    billing_account_id: null,
  });
  const q = await api(page, 'POST', '/api/v1/queue', {
    patient_id: patient.id, appointment_id: null, department: 'General', priority: 'NORMAL',
  });
  const encounter = await api(page, 'POST', `/api/v1/queue/${q.id}/start`, {});
  const test = await api(page, 'POST', '/api/v1/lab-tests', {
    display_name: 'Polish Malaria Test', category: 'Hematology', specimen_type: 'Blood',
    tube_type: 'EDTA - Purple Top', unit: 'parasites/uL', ref_low: null, ref_high: null,
    ref_text: null, critical_low: null, critical_high: null, price_ugx: 2000,
    value_type: 'TEXT', allowed_values: [], normal_values: [], plain_explanation: null,
    quick_comments: [], component_ids: [], synonyms: null, loinc_code: null,
  });
  await api(page, 'POST', '/api/v1/lab-orders', {
    patient_id: patient.id, encounter_id: encounter.id,
    test_ids: [test.id], priority: 'ROUTINE', reason: 'Polish demo',
  });

  // Navigate via the workspace menu and open the order from the worklist.
  await page.getByRole('button', { name: 'Clinical', exact: true }).click();
  await page.getByRole('button', { name: 'Laboratory & Imaging', exact: true }).first().click();
  await page.locator('[aria-label="Lab orders"] button', { hasText: 'Polish Demo' }).first().click();
  await expect(page.getByRole('heading', { level: 3, name: /Polish Demo/ })).toBeVisible();
  await page.getByRole('button', { name: 'Cancel order' }).click();
  await page.locator('#la-cancel-reason').fill('ordered by mistake');
  await page.getByRole('button', { name: 'Yes, cancel order' }).click();
  await expect(page.getByText('This order was cancelled.').first()).toBeVisible();

  // Queue edit applies to active (not yet started) entries: add a fresh walk-in.
  const p2 = await api(page, 'POST', '/api/v1/patients', {
    first_name: 'Queue', last_name: 'Edit Demo', sex: 'M',
    date_of_birth: '1983-04-01', dob_estimated: false,
    phone: null, address: null, next_of_kin: null, next_of_kin_phone: null,
    allergies: null, blood_group: null, chronic_conditions: null,
    billing_account_id: null,
  });
  await api(page, 'POST', '/api/v1/queue', {
    patient_id: p2.id, appointment_id: null, department: 'General', priority: 'NORMAL',
  });
  // The workspace menu shows the active rail group, so switch to Front desk first.
  await page.getByRole('button', { name: 'Front desk', exact: true }).click();
  await page.getByRole('button', { name: 'Queue', exact: true }).first().click();
  await page.locator('[aria-label="Today\'s queue"] button', { hasText: 'Queue Edit Demo' }).first().click();
  // Triage detail has the Edit priority / department action.
  await page.getByRole('button', { name: 'Edit priority / department' }).click();
  const editDialog = page.getByRole('dialog');
  await editDialog.getByRole('radio', { name: 'Urgent', exact: true }).click();
  await page.locator('#qu-edit-department').fill('Dental');
  await page.getByRole('button', { name: 'Save changes' }).click();
  await expect(page.getByText('URGENT').first()).toBeVisible();
  await expect(page.getByText('Dental').first()).toBeVisible();
});
