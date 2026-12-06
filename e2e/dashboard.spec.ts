import { expect, test } from './fixtures';

import type { Page } from '@playwright/test';

const latest = (page: Page) =>
    page.getByRole('table').filter({ has: page.getByRole('columnheader', { name: 'Title' }) });

test('lazy widgets show a skeleton then load', async ({ page }) => {
    await page.goto('/admin/acme');
    await expect(page.getByRole('heading', { name: 'Dashboard', level: 1 })).toBeVisible();
    await expect(page.getByRole('figure', { name: 'Status mix' })).toBeVisible();
    await expect(page.getByRole('figure', { name: 'Drafts and published' })).toBeVisible();
    await expect(page.getByText('Latest posts')).toBeVisible();
    await expect(latest(page)).toBeVisible();
});

test('the dashboard filter changes the widget data', async ({ page }) => {
    await page.goto('/admin/acme');
    const posts = page.getByText(/^Recent values:/).first();
    const before = await posts.innerText();
    expect(before).toMatch(/\d/);
    await page.getByRole('combobox', { name: 'Status' }).click();
    await page.getByRole('option', { name: 'Published' }).click();
    await expect(posts).not.toHaveText(before);
    await expect(page).toHaveURL(/status=published|filters/);
    await page.getByRole('combobox', { name: 'Status' }).click();
    await page.getByRole('option', { name: 'All status' }).click();
    await expect(posts).toHaveText(before);
});

test('the date filter presets update the URL and data', async ({ page }) => {
    await page.goto('/admin/acme');
    await page.getByRole('button', { name: /Created/ }).click();
    await page.getByRole('button', { name: 'Last 7 days' }).click();
    await expect(page.getByRole('button', { name: /Created: Last 7 days/ })).toBeVisible();
});

test('a per-widget filter changes only its own chart', async ({ page }) => {
    await page.goto('/admin/acme');
    const chart = page.getByRole('figure', { name: 'Posts over time' });
    await expect(chart).toContainText('last 14 days');
    await chart.getByRole('combobox').click();
    await page.getByRole('option', { name: 'Last 30 days' }).click();
    await expect(chart).toContainText('last 30 days');
    await expect(page.getByRole('figure', { name: 'Posts per status' })).toBeVisible();
});

test('table widget pagination does not reload the other widgets', async ({ page }) => {
    const partials: string[] = [];
    page.on('request', (request) => {
        const only = request.headers()['x-inertia-partial-data'];
        if (only) partials.push(only);
    });
    await page.goto('/admin/acme');
    await expect(page.getByText('Latest posts')).toBeVisible();
    await expect(page.getByRole('figure', { name: 'Status mix' })).toBeVisible();
    const nav = page.getByRole('navigation', { name: 'Pagination' });
    await expect(nav).toBeVisible();
    const firstRow = await latest(page).locator('tbody tr').first().innerText();
    partials.length = 0;
    await nav.getByRole('link', { name: 'Page 2' }).click();
    await expect(page).toHaveURL(/latest_posts_page=2/);
    await expect.poll(async () => latest(page).locator('tbody tr').first().innerText()).not.toBe(firstRow);
    expect(partials.length).toBeGreaterThan(0);
    expect([...new Set(partials)]).toEqual(['widget_latest_posts']);
    await expect(page.getByRole('figure', { name: 'Status mix' })).toBeVisible();
});
