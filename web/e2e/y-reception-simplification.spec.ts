import { expect, test } from '@playwright/test';

// Runs after smoke.spec.ts (shared throwaway DB, where reception1 was created
// with the temporary PIN 2468 and changed it to 1357). Verifies the reception
// simplifications: role-appropriate Overview, register → queue hand-off, and
// no clinical hand-off button for Reception.
test('reception: role-focused overview and register straight into queue', async ({ page }) => {
  await page.goto('/');
  await page.setDefaultTimeout(20_000);
  await page.locator('#ap-username').fill('reception1');
  await page.locator('#ap-field').fill('1357');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible({ timeout: 60_000 });

  // Only workspaces this role can open appear as Overview tiles.
  await expect(page.getByRole('button', { name: /Waiting today/ })).toBeVisible();
  await expect(page.getByRole('button', { name: /Unpaid invoices/ })).toBeVisible();
  await expect(page.getByRole('button', { name: /Pending prescriptions/ })).toHaveCount(0);
  await expect(page.getByText(/Medicines low on stock/)).toHaveCount(0);
  // No Clinical rail entry for this role (it would only open an empty pane).
  await expect(page.getByRole('button', { name: 'Clinical', exact: true })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Front desk', exact: true })).toBeVisible();

  // Overview starts with only its own link; Front desk opens the patient links.
  await expect(page.getByRole('button', { name: 'Patients' })).toHaveCount(0);
  await page.getByRole('button', { name: 'Front desk', exact: true }).click();

  // Register a patient with only the essentials.
  await page.getByRole('button', { name: 'Patients' }).first().click();
  await page.locator('#main-content button', { hasText: 'New patient' }).click();
  await page.locator('#pf-first-name').fill('Front Desk');
  await page.locator('#pf-last-name').fill('Simplify');
  await page.getByLabel('Sex').click();
  await page.getByRole('option', { name: 'Female' }).click();
  await page.getByRole('button', { name: 'Register', exact: true }).click();
  const row = page.locator('table tbody tr', { hasText: 'Simplify' });
  await expect(row).toBeVisible();

  // The row's primary action hands the selected patient straight to Add walk-in
  // — no second picker search and no "Pick a patient first" error.
  await row.getByRole('button', { name: 'Add to queue' }).click();
  const dialog = page.getByRole('dialog', { name: 'Add walk-in' });
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole('button', { name: 'Clear patient' })).toBeVisible();
  await dialog.getByRole('button', { name: 'Add to queue' }).click();
  await expect(page.locator('[aria-label="Today\'s queue"]').getByText('Simplify').first()).toBeVisible();

  // Triage vitals are visible (optional) in the detail; clinical hand-off belongs to other roles.
  await page.locator('[aria-label="Today\'s queue"] button', { hasText: 'Front Desk Simplify' }).first().click();
  await expect(page.getByText(/Triage vitals/)).toBeVisible();
  await expect(page.getByRole('dialog').getByRole('button', { name: /^Call Front Desk Simplify/ })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Start encounter' })).toHaveCount(0);
  await expect(page.getByText('Open in Consultation →')).toHaveCount(0);

  // Saved triage readings stay visible and populated for this visit.
  await expect(page.locator('#tr-temp-c')).toBeVisible();
  await page.locator('#tr-temp-c').fill('38.5');
  await page.locator('#tr-pulse').fill('110');
  await page.getByRole('button', { name: 'Save triage vitals' }).click();
  await expect(page.locator('#tr-temp-c')).toHaveValue('38.5');
  await expect(page.locator('#tr-pulse')).toHaveValue('110');
  await expect(page.getByText(/Triage vitals/)).toBeVisible();

  // Adding the same patient again is blocked before submit by the duplicate guard.
  await page.getByRole('dialog').getByRole('button', { name: 'Close' }).click();
  await page.getByRole('button', { name: 'Add walk-in' }).click();
  const dupDialog = page.getByRole('dialog', { name: 'Add walk-in' });
  await expect(dupDialog.getByText(/Already in today's queue/)).toBeVisible();
  await expect(dupDialog.getByRole('button', { name: 'Add to queue' })).toBeDisabled();
  await dupDialog.getByRole('button', { name: 'Open existing entry' }).click();
  await expect(page.locator('#qu-triage-heading')).toContainText('Front Desk Simplify');
});
