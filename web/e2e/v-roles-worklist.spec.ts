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

async function signIn(page: Page, username: string, credential: string) {
  await page.locator('#ap-username').fill(username);
  await page.locator('#ap-field').fill(credential);
  await page.getByRole('button', { name: 'Sign in' }).click();
}

async function signOut(page: Page) {
  await page.getByRole('button', { name: /Account menu for/ }).click();
  await page.getByRole('menuitem', { name: 'Log out' }).click();
  await expect(page.getByRole('heading', { name: 'Welcome back' })).toBeVisible({ timeout: 60_000 });
}

// Runs after smoke.spec.ts (shared throwaway DB): verifies the live
// worklist is role-focused — clinicians see consultations and lab
// results, never dispensing or billing — including after role switches.
test('clinician worklist is role-focused and cache does not leak across logins', async ({ page }) => {
  test.setTimeout(180_000);
  await page.goto('/');
  await page.setDefaultTimeout(20_000);
  if (await page.getByRole('heading', { name: 'Create the administrator' }).isVisible().catch(() => false)) {
    await page.locator('#ap-administrator-username').fill('e2eadmin');
    await page.locator('#ap-password-8-characters').fill('e2epass123');
    await page.getByRole('button', { name: 'Create administrator' }).click();
  } else {
    await expect(page.getByRole('heading', { name: 'Welcome back' })).toBeVisible({ timeout: 60_000 });
    await signIn(page, 'e2eadmin', 'e2epass123');
  }
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible({ timeout: 60_000 });

  // Create a clinician with a temporary PIN.
  await api(page, 'POST', '/api/v1/users', {
    username: 'drdemo', credential: '2468', role: 'CLINICIAN',
  });

  // Seed work in every department so wrong-role rows would be visible if leaked.
  const patient = await api(page, 'POST', '/api/v1/patients', {
    first_name: 'Role', last_name: 'Demo', sex: 'F',
    date_of_birth: '1989-03-03', dob_estimated: false,
    phone: null, address: null, next_of_kin: null, next_of_kin_phone: null,
    allergies: 'Penicillin', blood_group: null, chronic_conditions: null,
    billing_account_id: null,
  });
  const q = await api(page, 'POST', '/api/v1/queue', {
    patient_id: patient.id, appointment_id: null, department: 'General', priority: 'NORMAL',
  });
  const encounter = await api(page, 'POST', `/api/v1/queue/${q.id}/start`, {});
  const med = await api(page, 'POST', '/api/v1/medicines', {
    code: 'ROLE-PARA', name: 'Role Paracetamol', generic_name: 'Paracetamol',
    strength: '500mg', dosage_form: 'Tablet', unit: 'tablet', selling_price: 1000,
    track_expiry: true,
  });
  await api(page, 'POST', '/api/v1/stock-receipts', {
    reference: 'ROLE-DN1', supplier: 'Demo',
    lines: [{
      medicine_id: med.id, batch_number: 'ROLE-B1', auto_batch_number: false,
      expiry_date: '2028-01-01', no_expiry_on_pack: false,
      purchase_price: 500, selling_price: 1000, quantity: 10,
    }],
  });
  await api(page, 'POST', `/api/v1/encounters/${encounter.id}/prescriptions`, {
    items: [{
      medicine_id: med.id, dose: '500mg', route: 'oral',
      frequency: 'twice daily', duration: '2 days', quantity: 4, instructions: '',
    }],
  });
  const lab = await api(page, 'POST', '/api/v1/lab-tests', {
    display_name: 'Role Malaria Test', category: 'Hematology', specimen_type: 'Blood',
    tube_type: 'EDTA - Purple Top', unit: 'parasites/uL', ref_low: null, ref_high: null,
    ref_text: null, critical_low: null, critical_high: null, price_ugx: 3000,
    value_type: 'TEXT', allowed_values: [], normal_values: [], plain_explanation: null,
    quick_comments: [], component_ids: [], synonyms: null, loinc_code: null,
  });
  await api(page, 'POST', '/api/v1/lab-orders', {
    patient_id: patient.id, encounter_id: encounter.id,
    test_ids: [lab.id], priority: 'ROUTINE', reason: 'Role demo',
  });
  await api(page, 'POST', `/api/v1/encounters/${encounter.id}/invoice`, {});

  // Admin sees dispensing + unpaid invoices too.
  await page.getByRole('button', { name: 'Clinical', exact: true }).click();
  await expect(page.getByRole('region', { name: 'Live worklist' }).getByText(/Rx ·/)).toBeVisible();

  // Sign out -> sign in as clinician (forced credential change).
  await signOut(page);
  await signIn(page, 'drdemo', '2468');
  await expect(page.getByRole('heading', { name: 'Set a new credential' })).toBeVisible();
  await page.locator('#ap-current-credential').fill('2468');
  await page.locator('#ap-new-credential').fill('1357');
  await page.getByRole('button', { name: 'Update credential' }).click();
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible({ timeout: 60_000 });

  const worklist = page.getByRole('region', { name: 'Live worklist' });
  await expect(worklist.getByText('My consultations')).toBeVisible();
  await expect(worklist.getByText(/Role Demo/)).toBeVisible();
  await expect(worklist.getByText(/Rx ·/)).toHaveCount(0);
  await expect(worklist.getByText(/due ·/)).toHaveCount(0);
  await expect(worklist.getByText('Pending dispensing')).toHaveCount(0);
  // Role-gated navigation and no finance number in the shortcut.
  await expect(page.getByRole('button', { name: 'Pharmacy', exact: true })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Billing & Finance', exact: true })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Consultation', exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Laboratory & Imaging', exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: /outstanding/ })).toHaveCount(0);

  // Switch back to admin -> cached Rx must be visible again, then back to
  // clinician -> no Rx rows (query cache cleared on logout).
  await signOut(page);
  await signIn(page, 'e2eadmin', 'e2epass123');
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible({ timeout: 60_000 });
  await expect(page.getByRole('region', { name: 'Live worklist' }).getByText(/Rx ·/)).toBeVisible();
  await signOut(page);
  await signIn(page, 'drdemo', '1357');
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible({ timeout: 60_000 });
  await expect(page.getByRole('region', { name: 'Live worklist' }).getByText(/Rx ·/)).toHaveCount(0);
});
