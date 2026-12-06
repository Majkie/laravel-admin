import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';

const stamp = Date.now().toString(36);
const postTitle = `E2E Shared Post ${stamp}`;
const banner = 'This record was changed by someone else after you opened it.';

let editUrl = '';

test.describe.configure({ mode: 'serial' });

async function saveElsewhere(page: Page, change: (other: Page) => Promise<void>) {
    const other = await page.context().newPage();
    await other.goto(editUrl);
    await change(other);
    await other.getByRole('button', { name: 'Save changes' }).click();
    await expect(other).not.toHaveURL(/\/edit$/);
    await other.close();
}

test('a post to share is created', async ({ page }) => {
    await page.goto('/admin/acme/posts/create');
    await page.getByRole('textbox', { name: 'Title' }).fill(postTitle);
    await page.getByRole('textbox', { name: 'Summary' }).click();
    await page.keyboard.type('Shared summary');
    await page.getByRole('combobox', { name: 'Status' }).click();
    await page.getByRole('option', { name: 'Draft' }).click();
    await page.getByRole('button', { name: 'Create post' }).click();
    await expect(page).toHaveURL(/\/admin\/acme\/posts$/);
    await page.getByRole('searchbox', { name: 'Search' }).fill(postTitle);
    await page.locator('tbody tr').first().getByRole('link', { name: 'View' }).click();
    await expect(page).toHaveURL(/\/admin\/acme\/posts\/\d+$/);
    editUrl = `${new URL(page.url()).pathname}/edit`;
});

test('a stale save is refused, merged with the other change and saved on the second try', async ({ page }) => {
    await page.goto(editUrl);
    await saveElsewhere(page, async (other) => {
        await other.getByRole('combobox', { name: 'Status' }).click();
        await other.getByRole('option', { name: 'Published' }).click();
    });

    const body = page.getByRole('textbox', { name: 'Body (optional)' });
    await body.fill('Written in the first tab.');
    await page.getByRole('button', { name: 'Save changes' }).click();

    await expect(page.getByText(banner)).toBeVisible();
    await expect(page).toHaveURL(/\/edit$/);
    await expect(body).toHaveValue('Written in the first tab.');
    await expect(page.getByRole('combobox', { name: 'Status' })).toContainText('Published');

    await page.getByRole('button', { name: 'Save changes' }).click();
    await expect(page).not.toHaveURL(/\/edit$/);

    await page.goto(editUrl);
    await expect(page.getByRole('textbox', { name: 'Body (optional)' })).toHaveValue('Written in the first tab.');
    await expect(page.getByRole('combobox', { name: 'Status' })).toContainText('Published');
    await expect(page.getByText(banner)).toHaveCount(0);
});

test('a field both sides changed asks which value to keep', async ({ page }) => {
    await page.goto(editUrl);
    await saveElsewhere(page, async (other) => {
        await other.getByRole('textbox', { name: 'Title' }).fill(`${postTitle} theirs`);
    });

    const title = page.getByRole('textbox', { name: 'Title' });
    await title.fill(`${postTitle} mine`);
    await page.getByRole('button', { name: 'Save changes' }).click();

    await expect(page.getByText(banner)).toBeVisible();
    await expect(title).toHaveValue(`${postTitle} mine`);
    await expect(page.getByText(`${postTitle} theirs`).first()).toBeVisible();

    await page.getByRole('button', { name: 'Use theirs', exact: true }).click();
    await expect(title).toHaveValue(`${postTitle} theirs`);
    await expect(page.getByRole('button', { name: 'Use theirs', exact: true })).toHaveCount(0);

    await page.getByRole('button', { name: 'Save changes' }).click();
    await expect(page).not.toHaveURL(/\/edit$/);
});
