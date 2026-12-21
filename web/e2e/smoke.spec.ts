import { expect, test } from '@playwright/test';

// Fresh throwaway DB per run (see playwright.config.ts): first visit
// must offer administrator bootstrap, then land on the dashboard.
test('bootstrap administrator and land on dashboard', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'Create the administrator' })).toBeVisible();
  await page.locator('#ap-administrator-username').fill('e2eadmin');
  await page.locator('#ap-password-8-characters').fill('e2epass123');
  await page.getByRole('button', { name: 'Create administrator' }).click();
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible();
});

test('sign in and open Patients', async ({ page }) => {
  await page.goto('/');
  // The bootstrap test above created e2eadmin in the same run's DB.
  await page.locator('#ap-username').fill('e2eadmin');
  await page.locator('#ap-field').fill('e2epass123');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible();

  await page.getByRole('button', { name: 'Patients' }).first().click();
  await expect(
    page.getByPlaceholder('Search name or patient number (e.g. PT-000124)…'),
  ).toBeVisible();
});
