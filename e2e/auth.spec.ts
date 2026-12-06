import { allow, expect, login, test } from './fixtures';

const anonymous = { cookies: [], origins: [] };

test.describe('guest', () => {
    test.use({ storageState: anonymous });

    test('guests are sent to the login page', async ({ page }) => {
        await page.goto('/admin/acme/posts');
        await expect(page).toHaveURL(/\/admin\/login/);
        await expect(page.getByRole('button', { name: /sign in|log in/i })).toBeVisible();
    });

    test('auth forms show no character counter', async ({ page }) => {
        await page.goto('/admin/login');
        await expect(page.getByLabel('Email')).toBeVisible();
        await expect(page.getByText(/\d+ \/ \d+/)).toHaveCount(0);
    });

    test('a wrong password shows an error and stays on the login page', async ({ page }) => {
        await page.goto('/admin/login');
        await page.getByLabel('Email').fill('admin@example.com');
        await page.getByLabel('Password', { exact: true }).fill('not-the-password');
        await page.getByRole('button', { name: /sign in|log in/i }).click();
        await expect(page).toHaveURL(/\/admin\/login/);
        await expect(
            page.getByRole('alert').or(page.locator('[data-slot="field-error"], .text-destructive')).first(),
        ).toBeVisible();
    });

    test('sign in then sign out', async ({ page }) => {
        await login(page);
        await expect(page).toHaveURL(/\/admin\/acme/);
        await expect(page.getByRole('heading', { name: 'Dashboard', level: 1 })).toBeVisible();
        await page.getByRole('button', { name: /admin@example.com/ }).click();
        await page.getByRole('menuitem', { name: 'Sign out' }).click();
        await expect(page).toHaveURL(/\/admin\/login/);
        await page.goto('/admin/acme/posts');
        await expect(page).toHaveURL(/\/admin\/login/);
    });

    test('the forgot-password page renders and accepts an email', async ({ page }) => {
        await page.goto('/admin/login');
        await page.getByRole('link', { name: /forgot/i }).click();
        await expect(page).toHaveURL(/forgot-password/);
        await expect(page.getByRole('textbox', { name: 'Email address' })).toBeVisible();
        await expect(page.getByRole('button', { name: 'Email reset link' })).toBeVisible();
        await page.getByRole('textbox', { name: 'Email address' }).fill('admin@example.com');
        await page.getByRole('button', { name: 'Email reset link' }).click();
        await expect(page.getByText(/we have sent it a reset link/)).toBeVisible();
    });
});

test('profile can be updated', async ({ page }) => {
    await page.goto('/admin/profile');
    const name = page.getByRole('textbox', { name: 'Name' });
    await expect(name).toHaveValue('Admin');
    await name.fill('Admin Renamed');
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(page.getByRole('button', { name: /Admin Renamed/ })).toBeVisible();
    await name.fill('Admin');
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(page.getByRole('button', { name: /^A Admin admin@example\.com/ })).toBeVisible();
});

test('profile validation errors show on an empty name', async ({ page }) => {
    allow(page, /http 422/);
    await page.goto('/admin/profile');
    await page.getByRole('textbox', { name: 'Name' }).fill('');
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(page.locator('[aria-invalid="true"]').first()).toBeVisible();
    await page.goto('/admin/profile');
});
