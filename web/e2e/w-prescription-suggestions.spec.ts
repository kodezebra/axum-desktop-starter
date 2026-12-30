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

// Runs after smoke.spec.ts (shared throwaway DB). Verifies the curated
// diagnosis-driven medicine chips and the transparent quantity proposal:
// chips fill editable fields, the proposal shows its formula, and
// changing medicine never carries dose/frequency from the previous drug.
test('prescription suggestions stay reactive when the medicine changes', async ({ page }) => {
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

  const patient = await api(page, 'POST', '/api/v1/patients', {
    first_name: 'Suggestion', last_name: 'Test', sex: 'M',
    date_of_birth: '1988-01-01', dob_estimated: false,
    phone: null, address: null, next_of_kin: null, next_of_kin_phone: null,
    allergies: null, blood_group: null, chronic_conditions: null, billing_account_id: null,
  });
  await api(page, 'POST', '/api/v1/queue', {
    patient_id: patient.id, appointment_id: null, department: 'General', priority: 'NORMAL',
  });
  await api(page, 'POST', '/api/v1/medicines', {
    code: 'SUG-AMOX', name: 'Amoxicillin Test', generic_name: 'amoxicillin',
    strength: '500mg', dosage_form: 'Tablet', unit: 'tablet', selling_price: 2000,
    track_expiry: false,
  });
  await api(page, 'POST', '/api/v1/medicines', {
    code: 'SUG-AZI', name: 'Azithromycin Test', generic_name: 'azithromycin',
    strength: '250mg', dosage_form: 'Tablet', unit: 'tablet', selling_price: 0,
    track_expiry: false,
  });

  await page.getByRole('button', { name: 'Front desk', exact: true }).click();
  await page.getByRole('button', { name: 'Queue', exact: true }).first().click();
  await expect(page.getByRole('heading', { name: "Today's queue" })).toBeVisible();
  await page.getByRole('button', { name: /Call Suggestion Test/ }).click();
  await page.getByRole('button', { name: /Start encounter for Suggestion Test/ }).click();

  const encounters = await api(page, 'GET', `/api/v1/patients/${patient.id}/encounters`);
  const encounterId = encounters[0].id as string;
  await api(page, 'POST', `/api/v1/encounters/${encounterId}/diagnoses`, {
    icd10_code: 'J18.9', description: 'Pneumonia, organism unspecified',
    diagnosis_type: 'PROVISIONAL', catalogue_id: null, save_to_catalogue: false,
  });

  await page.getByRole('button', { name: /Open in Consultation/ }).click();
  await page.getByRole('tab', { name: /Prescriptions/ }).click();

  // Unpriced medicines are visible in the curated suggestion box.
  const suggestionBox = page.getByText('Suggested for your diagnoses — tap a medicine', { exact: false });
  await expect(suggestionBox).toBeVisible();
  const amoxChip = page.getByRole('button', { name: /Select Amoxicillin Test from Pneumonia/ });
  const aziChip = page.getByRole('button', { name: /Select Azithromycin Test from Pneumonia/ });
  await expect(amoxChip).toBeVisible();
  await expect(aziChip).toContainText('(no price)');

  // First selection: choose medicine, fill dose/frequency/duration, apply.
  await amoxChip.click();
  await expect(page.locator('#co-dose')).toHaveValue('');
  await page.locator('#co-dose').fill('1');
  await page.getByRole('button', { name: 'Twice daily' }).click();
  await page.getByRole('button', { name: '5 days' }).click();
  const useQty = page.getByRole('button', { name: /^Use \d+$/ });
  await expect(useQty).toBeVisible();
  await expect(page.getByText(/Quantity calculation: 1 × 2\/day × 5 days = 10/)).toBeVisible();
  await useQty.click();
  await expect(page.locator('#co-quantity')).toHaveValue('10');

  // Changing the medicine must reset carried-over fields and offer a
  // fresh "Use this" on the 2nd selection (never stuck in "Applied").
  await page.getByRole('button', { name: 'Clear medicine' }).click();
  await aziChip.click();
  await expect(page.locator('#co-dose')).toHaveValue('');
  await expect(page.locator('#co-quantity')).toHaveValue('1');
  await page.locator('#co-dose').fill('1');
  await page.getByRole('button', { name: 'Twice daily' }).click();
  await page.getByRole('button', { name: '5 days' }).click();
  await expect(page.getByRole('button', { name: 'Use 10', exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Use 10', exact: true }).click();
  await expect(page.locator('#co-quantity')).toHaveValue('10');
});
