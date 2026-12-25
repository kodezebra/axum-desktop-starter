import { expect, test, type Page } from '@playwright/test';

// Runs after smoke.spec.ts (shared throwaway DB in playwright.config.ts):
// sign in with the administrator bootstrapped there, or bootstrap one
// if this spec is run on its own.
async function ensureSignedIn(page: Page) {
  await page.goto('/');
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
}

test('/help works before sign-in and from the header', async ({ page }) => {
  // A direct /help visit works even before signing in (sign-in help).
  await page.goto('/help/signing-in');
  await expect(page.getByRole('heading', { name: 'Signing in, PINs and passwords' })).toBeVisible();
  await expect(page.getByText('You are reading help before signing in')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Back to sign in' })).toBeVisible();

  await page.getByRole('button', { name: 'Back to sign in' }).click();
  await ensureSignedIn(page);

  // Header Help button is one click away.
  await page.getByRole('button', { name: 'Help and user manual' }).click();
  await expect(page).toHaveURL(/\/help$/);
  await expect(page.getByRole('heading', { name: 'Help & user manual' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Print full manual' })).toBeVisible();
});

test('search, articles, deep links, role filter and keyboard shortcut', async ({ page }) => {
  await ensureSignedIn(page);

  // Search narrows the topic list.
  await page.getByRole('button', { name: 'Help and user manual' }).click();
  await page.locator('#help-search').fill('receipt');
  await expect(page.locator('#main-content').getByRole('button', { name: /From charges to invoice to payment/i })).toBeVisible();
  await expect(page.locator('#main-content').getByRole('button', { name: /Manual: Payroll/ })).toHaveCount(0);
  await page.locator('#help-search').fill('');

  // Open a guide, check its actions, then open its workspace.
  await page.locator('#main-content').getByRole('button', { name: /From charges to invoice to payment/i }).click();
  await expect(page).toHaveURL(/\/help\/take-a-payment$/);
  await expect(page.getByRole('heading', { name: 'Charge the visit and take a payment' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Print this guide' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Open Billing & Finance' })).toBeVisible();
  await page.getByRole('button', { name: 'Open Billing & Finance' }).click();
  await expect(page).toHaveURL(/\/$/);
  await expect(page.getByRole('heading', { name: 'Billing & Finance' })).toBeVisible();

  // Keyboard shortcut Ctrl+/ opens help (reopening the last article);
  // deep links survive full reloads.
  await page.keyboard.press('Control+/');
  await expect(page).toHaveURL(/\/help(\/take-a-payment)?$/);
  await expect(
    page.getByRole('heading', { name: /Charge the visit and take a payment|Help & user manual/ }),
  ).toBeVisible();
  await page.goto('/help/working-offline');
  await expect(page.getByRole('heading', { name: 'When the connection to the host drops' })).toBeVisible();
  await page.reload();
  await expect(page.getByRole('heading', { name: 'When the connection to the host drops' })).toBeVisible();

  // Role filter highlights only matching guides (admin sees all).
  await page.getByLabel('Only show guides for my role').check();
  await expect(page.getByRole('button', { name: /Manual: Users & access/ })).toBeVisible();
  await expect(page.getByText(/No topics match/)).toHaveCount(0);

  // Sign-in screen offers a help link too.
  await page.getByRole('button', { name: /Account menu for/ }).click();
  await page.getByRole('menuitem', { name: 'Log out' }).click();
  await expect(page.getByRole('button', { name: /Need help signing in/ })).toBeVisible();
  await page.getByRole('button', { name: /Need help signing in/ }).click();
  await expect(page.getByRole('heading', { name: 'Signing in, PINs and passwords' })).toBeVisible();
});
