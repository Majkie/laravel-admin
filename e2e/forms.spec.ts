import { allow, expect, test } from './fixtures';

const stamp = Date.now().toString(36);
const postTitle = `E2E Complete Post ${stamp}`;
const postSlug = `e2e-complete-post-${stamp}`;

test.describe.configure({ mode: 'serial' });

test('the create form shows validation errors for required fields', async ({ page }) => {
    allow(page, /http 422/);
    await page.goto('/admin/acme/posts/create');
    await page.getByRole('button', { name: 'Create post' }).click();
    await expect(page.getByRole('textbox', { name: 'Title' })).toHaveAttribute('aria-invalid', 'true');
    await expect(page.getByText(/title.*required|required/i).first()).toBeVisible();
});

test('every field kind on the posts form saves and shows on the view page', async ({ page }) => {
    await page.goto('/admin/acme/posts/create');

    const title = page.getByRole('textbox', { name: 'Title' });
    await title.fill(postTitle);
    await expect(page.getByRole('textbox', { name: 'Slug (optional)' })).toHaveValue(postSlug);

    await page.getByRole('textbox', { name: 'Body (optional)' }).fill('Body text written by the e2e suite.');

    const keywords = page.getByRole('textbox', { name: 'Keywords (optional)' });
    await keywords.fill('alpha');
    await keywords.press('Enter');
    await keywords.fill('beta');
    await keywords.press('Enter');
    await expect(page.getByText('alpha', { exact: true })).toBeVisible();
    await expect(page.getByText('beta', { exact: true })).toBeVisible();

    await page.getByRole('combobox', { name: 'Status' }).click();
    await page.getByRole('option', { name: 'Published' }).click();

    await page.getByRole('button', { name: 'Publish on (optional)' }).click();
    await page.locator('[data-slot="calendar"] td:not([data-outside]) button').filter({ hasText: /^10$/ }).click();

    const reason = page.getByRole('textbox', { name: /^Feature reason/ });
    await expect(reason).toHaveCount(0);
    await page.getByRole('switch', { name: 'Featured' }).click();
    await expect(reason).toBeVisible();
    await reason.fill('Because the e2e suite says so.');

    await page.getByRole('combobox', { name: 'Author (optional)' }).click();
    await page
        .getByRole('listbox')
        .getByRole('option')
        .filter({ hasNotText: /^Create/ })
        .first()
        .click();

    await page.getByRole('combobox', { name: 'Tags (optional)' }).click();
    await page
        .getByRole('listbox')
        .getByRole('option')
        .filter({ hasNotText: /^Create/ })
        .first()
        .click();
    await page.keyboard.press('Escape');

    await expect(page.getByRole('combobox', { name: 'City (optional)' })).toBeVisible();
    await page.getByRole('combobox', { name: 'Country (optional)' }).click();
    await page.getByRole('option', { name: 'Germany' }).click();
    await page.getByRole('combobox', { name: 'City (optional)' }).click();
    await expect(page.getByRole('option', { name: 'Berlin' })).toBeVisible();
    await expect(page.getByRole('option', { name: 'Brussels' })).toHaveCount(0);
    await page.getByRole('option', { name: 'Berlin' }).click();

    await page
        .getByRole('group', { name: 'Cover (optional)' })
        .locator('input[type="file"]')
        .setInputFiles('e2e/files/pixel.png');
    await expect(page.getByRole('group', { name: 'Cover (optional)' }).getByText(/pixel\.png/)).toBeVisible();
    await page
        .getByRole('group', { name: 'Attachments (optional)' })
        .locator('input[type="file"]')
        .setInputFiles('e2e/files/attachment.csv');
    await expect(
        page.getByRole('group', { name: 'Attachments (optional)' }).getByText(/attachment\.csv/),
    ).toBeVisible();

    const summary = page.getByRole('textbox', { name: 'Summary' });
    await summary.click();
    await page.keyboard.type('Rich text summary');
    await page.getByRole('toolbar', { name: 'Summary formatting' }).getByRole('button', { name: 'Bold' }).click();
    await page.keyboard.type(' bolded');

    const notes = page.getByRole('textbox', { name: 'Editor notes (optional)' });
    await notes.fill('# Heading\n\nSome **markdown** text.');

    await page.getByRole('button', { name: 'Create post' }).click();
    await expect(page).toHaveURL(/\/admin\/acme\/posts$/);
    await page.getByRole('searchbox', { name: 'Search' }).fill(postTitle);
    await expect(page.locator('tbody tr').first()).toContainText(postTitle);
    await page.locator('tbody tr').first().getByRole('link', { name: 'View' }).click();
    await expect(page).toHaveURL(/\/admin\/acme\/posts\/\d+/);
    await expect(page.getByRole('heading', { name: postTitle }).first()).toBeVisible();
    await expect(page.getByText('alpha').first()).toBeVisible();
    await expect(page.getByText('Rich text summary').first()).toBeVisible();
    await expect(page.locator('strong', { hasText: 'bolded' }).first()).toBeVisible();
});

test('rich editor toolbar toggles formatting and undo works', async ({ page }) => {
    await page.goto('/admin/acme/posts/create');
    const editor = page.getByRole('textbox', { name: 'Summary' });
    await editor.click();
    await page.keyboard.type('hello');
    const toolbar = page.getByRole('toolbar', { name: 'Summary formatting' });
    await toolbar.getByRole('button', { name: 'Bulleted list' }).click();
    await expect(editor.locator('ul li')).toContainText('hello');
    await toolbar.getByRole('button', { name: 'Undo' }).click();
    await expect(editor.locator('ul')).toHaveCount(0);
});

test('markdown editor previews rendered markdown', async ({ page }) => {
    await page.goto('/admin/acme/posts/create');
    await page.getByRole('textbox', { name: 'Editor notes (optional)' }).fill('# Big title\n\n**strong text**');
    await page.getByRole('tab', { name: 'Preview' }).click();
    const panel = page.getByRole('tabpanel');
    await expect(panel.getByRole('heading', { name: 'Big title' })).toBeVisible();
    await expect(panel.locator('strong')).toHaveText('strong text');
    await page.getByRole('tab', { name: 'Write' }).click();
    await expect(page.getByRole('textbox', { name: 'Editor notes (optional)' })).toHaveValue(/Big title/);
});

test('the author select can create an author inline', async ({ page }) => {
    await page.goto('/admin/acme/posts/create');
    await page.getByRole('combobox', { name: 'Author (optional)' }).click();
    await page.getByRole('option', { name: 'Create author' }).click();
    const dialog = page.getByRole('dialog');
    await expect(dialog).toBeVisible();
    await dialog.getByRole('textbox', { name: 'Name' }).fill(`Inline ${stamp}`);
    await dialog.getByRole('textbox', { name: 'Email' }).fill(`${stamp}@example.com`);
    await dialog.getByRole('button', { name: /create/i }).click();
    await expect(dialog).toBeHidden();
    await expect(page.getByRole('combobox', { name: 'Author (optional)' })).toHaveAttribute(
        'placeholder',
        `Inline ${stamp}`,
    );
});

test('slug uniqueness is checked when leaving the field', async ({ page }) => {
    allow(page, /http 422/);
    await page.goto('/admin/acme/posts/create');
    await page.getByRole('textbox', { name: 'Title' }).fill('Duplicate slug check');
    await page.getByRole('textbox', { name: 'Slug (optional)' }).fill(postSlug);
    await page.getByRole('textbox', { name: 'Body (optional)' }).click();
    await expect(page.getByText(/already|taken|unique/i).first()).toBeVisible();
});

test('editing a post keeps its values', async ({ page }) => {
    await page.goto('/admin/acme/posts');
    await page.getByRole('searchbox', { name: 'Search' }).fill(postTitle);
    await expect(page.locator('tbody tr').first()).toContainText(postTitle);
    await page.locator('tbody tr').first().getByRole('button', { name: 'More actions' }).click();
    await page.getByRole('menuitem', { name: 'Edit' }).click();
    await expect(page).toHaveURL(/\/edit/);
    await expect(page.getByRole('textbox', { name: 'Title' })).toHaveValue(postTitle);
    await page.getByRole('textbox', { name: 'Title' }).fill(`${postTitle} v2`);
    await page.getByRole('button', { name: /save/i }).first().click();
    await expect(page).toHaveURL(/\/admin\/acme\/posts$/);
    await page.getByRole('searchbox', { name: 'Search' }).fill(`${postTitle} v2`);
    await expect(page.locator('tbody tr').first()).toContainText(`${postTitle} v2`);
});
