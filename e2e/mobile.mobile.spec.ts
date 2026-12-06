import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';

const noPageOverflow = async (page: Page) => {
    const overflow = await page.evaluate(
        () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
    );
    expect(overflow).toBeLessThanOrEqual(1);
};

const withinViewport = async (page: Page, selector: string) => {
    const box = await page.locator(selector).first().boundingBox();
    const viewport = page.viewportSize()!;
    expect(box, `${selector} is rendered`).not.toBeNull();
    expect(box!.x).toBeGreaterThanOrEqual(-1);
    expect(box!.x + box!.width).toBeLessThanOrEqual(viewport.width + 1);
};

test('the sidebar is a drawer that opens, navigates and closes', async ({ page }) => {
    await page.goto('/admin/acme');
    await expect(page.getByRole('navigation', { name: 'Main' })).toBeHidden();
    await page.getByRole('button', { name: 'Toggle Sidebar' }).click();
    const drawer = page.getByRole('dialog');
    await expect(drawer.getByRole('navigation', { name: 'Main' })).toBeVisible();
    await drawer.getByRole('link', { name: 'Authors' }).click();
    await expect(page).toHaveURL(/\/authors/);
    await expect(drawer).toBeHidden();
    await noPageOverflow(page);
});

test('the tenant switcher and user menu fit the screen', async ({ page }) => {
    await page.goto('/admin/acme');
    await page.getByRole('button', { name: 'Toggle Sidebar' }).click();
    await page.getByRole('button', { name: 'Switch tenant' }).click();
    const menu = page.getByRole('menu');
    await expect(menu).toBeVisible();
    await withinViewport(page, '[role="menu"]');
    await page.keyboard.press('Escape');
    await page.getByRole('button', { name: /admin@example.com/ }).click();
    await withinViewport(page, '[role="menu"]');
});

test('the posts index is usable on a phone: search, filter, select and bulk bar', async ({ page }) => {
    await page.goto('/admin/acme/posts');
    await noPageOverflow(page);
    await page.getByRole('searchbox', { name: 'Search' }).fill('zzzznomatch');
    await expect(page.getByText(/no .* found|nothing|no results|no records/i).first()).toBeVisible();
    await page.getByRole('searchbox', { name: 'Search' }).fill('');
    await page.getByRole('combobox', { name: 'Status' }).click();
    await withinViewport(page, '[role="listbox"]');
    await page.getByRole('option', { name: 'Published' }).click();
    await expect(page.locator('tbody tr').first()).toBeVisible();
    await page
        .getByRole('checkbox', { name: /^Select row/ })
        .first()
        .check();
    const bar = page.getByRole('region', { name: 'Bulk actions' });
    await expect(bar).toBeVisible();
    await withinViewport(page, '[aria-label="Bulk actions"]');
    await noPageOverflow(page);
});

test('the row actions menu and a modal fit a phone', async ({ page }) => {
    await page.goto('/admin/acme/posts');
    await page.locator('tbody tr').first().getByRole('button', { name: 'More actions' }).click();
    await withinViewport(page, '[role="menu"]');
    await page.getByRole('menuitem', { name: 'Change status' }).click();
    await withinViewport(page, '[role="dialog"]');
    await page.getByRole('button', { name: 'Cancel' }).click();
});

test('the filters and the query builder open within the viewport', async ({ page }) => {
    await page.goto('/admin/acme/posts');
    await page.locator('button[aria-label="Created"]').click();
    await withinViewport(page, '[role="dialog"]');
    await page.keyboard.press('Escape');
    await page.getByRole('button', { name: 'Advanced' }).click();
    await withinViewport(page, '[role="dialog"]');
});

test('the create form stacks into one column and every section is reachable', async ({ page }) => {
    await page.goto('/admin/acme/posts/create');
    await noPageOverflow(page);
    for (const name of ['Title', 'Status', 'Cover (optional)', 'Editor notes (optional)']) {
        const control = page
            .getByRole('textbox', { name })
            .or(page.getByRole('combobox', { name }))
            .or(page.getByRole('group', { name }))
            .first();
        await control.scrollIntoViewIfNeeded();
        await expect(control).toBeVisible();
    }
    await page.getByRole('button', { name: 'Create post' }).scrollIntoViewIfNeeded();
    await expect(page.getByRole('button', { name: 'Create post' })).toBeInViewport();
});

test('the dashboard stacks widgets without horizontal overflow', async ({ page }) => {
    await page.goto('/admin/acme');
    await expect(page.getByRole('figure', { name: 'Status mix' })).toBeVisible();
    await noPageOverflow(page);
});

test('the command palette is full width on a phone', async ({ page }) => {
    await page.goto('/admin/acme');
    await page.getByRole('button', { name: /^Search/ }).click();
    await expect(page.getByRole('dialog', { name: 'Search' })).toBeVisible();
    await withinViewport(page, '[role="dialog"]');
});

test('the login page fits a phone', async ({ page, context }) => {
    await context.clearCookies();
    await page.goto('/admin/login');
    await expect(page.getByRole('button', { name: /sign in/i })).toBeInViewport();
    await noPageOverflow(page);
});

test('the views bar scrolls and keeps Save view pinned inside the screen', async ({ page }) => {
    await page.goto('/admin/acme/posts');
    const save = page.getByRole('button', { name: 'Save view' });
    await expect(save).toBeVisible();
    await withinViewport(page, 'button:has-text("Save view")');
    await noPageOverflow(page);
});
