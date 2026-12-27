import { expect, test, type Page } from '@playwright/test';

async function signIn(page: Page, username: string, credential: string) {
  await page.locator('#ap-username').fill(username);
  await page.locator('#ap-field').fill(credential);
  await page.getByRole('button', { name: 'Sign in' }).click();
}

// Fresh throwaway DB per run (see playwright.config.ts): first visit
// must offer administrator bootstrap, then land on the dashboard.
test('bootstrap administrator and land on dashboard', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'Create the administrator' })).toBeVisible();
  await page.locator('#ap-administrator-username').fill('e2eadmin');
  await page.locator('#ap-password-8-characters').fill('e2epass123');
  await page.getByRole('button', { name: 'Create administrator' }).click();
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible({ timeout: 60_000 });
});

test('sign in and open Patients', async ({ page }) => {
  await page.goto('/');
  // The bootstrap test above created e2eadmin in the same run's DB.
  await page.locator('#ap-username').fill('e2eadmin');
  await page.locator('#ap-field').fill('e2epass123');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible({ timeout: 60_000 });

  // Overview shows only its own link; group links live under their rail group.
  await expect(page.getByRole('button', { name: 'Patients' })).toHaveCount(0);
  await page.getByRole('button', { name: 'Front desk', exact: true }).click();
  await page.getByRole('button', { name: 'Patients' }).first().click();
  await expect(
    page.getByPlaceholder('Search name or patient number (e.g. PT-000124)…'),
  ).toBeVisible();
});

// Reception journey: admin creates a receptionist, who (after the
// forced first-login credential change) registers a patient and
// queues them as a walk-in — exercising roles, patient creation,
// picker search (FTS), and queue entry. Runs last; shares this
// file's bootstrapped DB.
test('reception: register patient and add walk-in to queue', async ({ page }) => {
  await page.goto('/');
  await signIn(page, 'e2eadmin', 'e2epass123');
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible({ timeout: 60_000 });

  // Admin creates the reception user (PIN login, must change at once).
  await page.getByRole('button', { name: 'Administration', exact: true }).click();
  await page.getByRole('button', { name: 'Users' }).click();
  await page.getByRole('button', { name: 'New user' }).click();
  await page.locator('#us-username').fill('reception1');
  await page.getByLabel('Role').click();
  await page.getByRole('option', { name: 'Reception' }).click();
  await page.locator('#us-field').fill('2468');
  await page.getByRole('button', { name: 'Create user' }).click();
  await expect(page.locator('table').getByText('reception1')).toBeVisible();

  // Sign out via the account menu, then sign in as reception.
  await page.getByRole('button', { name: 'Account menu for e2eadmin' }).click();
  await page.getByRole('menuitem', { name: 'Log out' }).click();
  await expect(page.getByRole('heading', { name: 'Welcome back' })).toBeVisible();
  await signIn(page, 'reception1', '2468');

  // Forced credential change on first login.
  await expect(page.getByRole('heading', { name: 'Set a new credential' })).toBeVisible();
  await page.locator('#ap-current-credential').fill('2468');
  await page.locator('#ap-new-credential').fill('1357');
  await page.getByRole('button', { name: 'Update credential' }).click();
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible({ timeout: 60_000 });

  // Role gating: reception sees front desk + billing, no clinical
  // workspaces (matrix: RECEPTION = patients, queue, billing).
  await expect(page.getByRole('button', { name: 'Clinical', exact: true })).toHaveCount(0);
  await page.getByRole('button', { name: 'Front desk', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Patients' }).first()).toBeVisible();
  await expect(page.getByRole('button', { name: 'Consultation', exact: true })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Pharmacy', exact: true })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Users', exact: true })).toHaveCount(0);

  // Register a patient.
  await page.getByRole('button', { name: 'Patients' }).first().click();
  await expect(page.getByRole('heading', { name: 'Patients' })).toBeVisible();
  // Scoped to main: the sidebar nav button is also named "New Patient".
  await page.locator('#main-content button', { hasText: 'New patient' }).click();
  await page.locator('#pf-first-name').fill('Reception');
  await page.locator('#pf-last-name').fill('Tester');
  await page.getByLabel('Sex').click();
  await page.getByRole('option', { name: 'Female' }).click();
  await page.getByRole('button', { name: 'Register', exact: true }).click();
  await expect(page.locator('table').getByText('Tester')).toBeVisible();

  // Queue them as a walk-in (picker search is debounce + FTS-backed).
  await page.getByRole('button', { name: 'Queue', exact: true }).click();
  await expect(page.getByRole('heading', { name: "Today's queue" })).toBeVisible();
  // Registering the patient selected them; the walk-in dialog starts
  // with that initial value, so explicitly pick it to set pickedPatientId.
  await page.getByRole('button', { name: 'Add walk-in' }).click();
  const dialog = page.getByRole('dialog', { name: 'Add walk-in' });
  await dialog.getByRole('button', { name: 'Clear patient' }).click();
  await dialog.locator('#qu-walkin-patient').fill('Tester');
  // Picker popover renders in a portal outside the dialog.
  await page.getByRole('option', { name: /Reception\s+Tester/ }).first().click();
  await dialog.getByRole('button', { name: 'Add to queue' }).click();
  await expect(page.locator('[aria-label="Today\'s queue"]').getByText('Tester').first()).toBeVisible();
});
