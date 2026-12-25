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

  await page.getByRole('button', { name: 'Queue', exact: true }).first().click();
  await expect(page.getByRole('heading', { name: "Today's queue" })).toBeVisible();

  // Inline No-show / Cancel on the queue row (not hidden in triage detail).
  const row1 = page.locator('[aria-label="Today\'s queue"] > div', { hasText: 'Queue Actions' });
  await expect(row1.getByRole('button', { name: 'No-show' })).toBeVisible();
  await expect(row1.getByRole('button', { name: 'Cancel' })).toBeVisible();
  await row1.getByRole('button', { name: 'No-show' }).click();
  await expect(page.getByText('Mark no-show for Queue Actions?')).toBeVisible();
  await page.getByRole('button', { name: 'Keep' }).click();
  await expect(row1.getByRole('button', { name: 'No-show' })).toBeVisible();
  await row1.getByRole('button', { name: 'No-show' }).click();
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
