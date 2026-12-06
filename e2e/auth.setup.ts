import { expect, test as setup } from '@playwright/test';

setup('sign in once and keep the session', async ({ page }) => {
    await page.goto('/admin/login');
    await page.getByLabel('Email').fill('admin@example.com');
    await page.getByLabel('Password', { exact: true }).fill('password');
    await page.getByRole('button', { name: /sign in|log in/i }).click();
    await expect(page).toHaveURL(/\/admin(\/|$)/);
    await expect(page).not.toHaveURL(/login/);
    await page.context().storageState({ path: 'e2e/.run-auth.json' });
});
