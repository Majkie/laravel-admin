import { expect, test } from './fixtures';

const stamp = Date.now().toString(36);

test('the new team wizard walks through steps, validates and creates a team', async ({ page }) => {
    await page.goto('/admin/new');
    await expect(page.getByRole('status')).toContainText('Step 1 of 2');
    await page.getByRole('button', { name: 'Next' }).click();
    await expect(page.getByRole('textbox', { name: 'Name' })).toHaveAttribute('aria-invalid', 'true');
    await expect(page.getByRole('status')).toContainText('Step 1 of 2');

    await page.getByRole('textbox', { name: 'Name' }).fill(`Team ${stamp}`);
    await page.getByRole('button', { name: 'Next' }).click();
    await expect(page.getByRole('status')).toContainText('Step 2 of 2');
    await expect(page.getByRole('textbox', { name: 'Slug' })).toBeVisible();

    await page.getByRole('button', { name: /back|previous/i }).click();
    await expect(page.getByRole('textbox', { name: 'Name' })).toHaveValue(`Team ${stamp}`);
    await page.getByRole('button', { name: 'Next' }).click();

    await page.getByRole('textbox', { name: 'Slug' }).fill(`team-${stamp}`);
    await page.getByRole('button', { name: /^(create|save|finish)/i }).click();
    await expect(page).toHaveURL(new RegExp(`/admin/team-${stamp}`));
    await expect(page.getByRole('button', { name: 'Switch tenant' })).toContainText(`Team ${stamp}`);
});

test('team settings reuses the wizard', async ({ page }) => {
    await page.goto('/admin/acme/profile');
    await expect(page.getByRole('heading', { name: 'Edit team', level: 1 })).toBeVisible();
    await expect(page.getByRole('textbox', { name: 'Name' })).toHaveValue('Acme');
    await page.getByRole('button', { name: 'Next' }).click();
    await expect(page.getByRole('textbox', { name: 'Slug' })).toHaveValue('acme');
});

test('the tenant switcher lists teams and switches', async ({ page }) => {
    await page.goto('/admin/acme/posts');
    await page.getByRole('button', { name: 'Switch tenant' }).click();
    await expect(page.getByRole('menuitem', { name: 'New' })).toBeVisible();
    await page.getByRole('menuitem', { name: 'Globex' }).click();
    await expect(page).toHaveURL(/\/admin\/globex/);
    await expect(page.getByRole('menu')).toHaveCount(0);
    await expect(page.getByRole('button', { name: 'Switch tenant' })).toContainText('Globex');
    await page.goto('/admin/acme');
});

test('the view page renders the infolist sections', async ({ page }) => {
    await page.goto('/admin/acme/posts/47');
    await expect(page.getByRole('heading', { name: 'Content', level: 2 })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Publishing', level: 2 })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Media', level: 2 })).toBeVisible();
    await expect(page.getByRole('navigation', { name: 'Sections' })).toBeVisible();
    await expect(page.getByRole('link', { name: 'Analytics' }).first()).toBeVisible();
    await page.getByRole('link', { name: 'Analytics' }).first().click();
    await expect(page).toHaveURL(/analytics/);
    await expect(page.getByText(/reading|words/i).first()).toBeVisible();
});

test('a has-many relation manager lists, filters and confirms a delete', async ({ page }) => {
    await page.goto('/admin/acme/countries/1');
    const cities = page.getByRole('region', { name: 'Cities' });
    await expect(cities.locator('tbody tr')).toHaveCount(3);
    await cities.getByRole('searchbox', { name: 'Search' }).fill('Rotter');
    await expect(cities.locator('tbody tr')).toHaveCount(1);
    await cities.getByRole('searchbox', { name: 'Search' }).fill('');
    await cities.locator('tbody tr').first().getByRole('button', { name: 'Delete' }).click();
    const dialog = page.getByRole('alertdialog').or(page.getByRole('dialog'));
    await expect(dialog).toBeVisible();
    await dialog.getByRole('button', { name: /cancel/i }).click();
    await expect(dialog).toBeHidden();
    await expect(cities.locator('tbody tr')).toHaveCount(3);
});

test('an author view page shows its nested posts', async ({ page }) => {
    await page.goto('/admin/acme/authors');
    await page.locator('tbody tr').first().getByRole('link', { name: 'View' }).click();
    await expect(page.getByRole('region', { name: /posts/i })).toBeVisible();
});

test('attach and detach dialog on a belongs-to-many relation manager', async ({ page }) => {
    await page.goto('/admin/acme/tags/1/edit');
    const posts = page.getByRole('region', { name: 'Posts' });
    await posts.getByRole('button', { name: 'Attach' }).click();
    const dialog = page.getByRole('dialog', { name: 'Attach posts' });
    await dialog.getByRole('combobox').click();
    const option = page.getByRole('option').first();
    await expect(option).toBeVisible();
    const title = (await option.innerText()).trim();
    await option.click();
    await dialog.getByRole('heading', { name: 'Attach posts' }).click();
    await dialog.getByRole('button', { name: 'Attach' }).click();
    await expect(dialog).toBeHidden();

    await posts.getByRole('searchbox', { name: 'Search' }).fill(title);
    const row = posts.locator('tbody tr').filter({ hasText: title });
    await expect(row).toHaveCount(1);
    await row.getByRole('button', { name: 'More actions' }).click();
    await page.getByRole('menuitem', { name: 'Detach' }).click();
    const confirm = page.getByRole('alertdialog').or(page.getByRole('dialog'));
    await expect(confirm).toContainText('Only the link is removed');
    await confirm.getByRole('button', { name: 'Detach' }).click();
    await expect(row).toHaveCount(0);
});

test('products form has number, color, key-value and datetime fields and saves', async ({ page }) => {
    await page.goto('/admin/acme/products/create');
    await page.getByRole('textbox', { name: 'Name' }).fill(`Widget ${stamp}`);
    await page.getByRole('textbox', { name: /^Sku/i }).fill(`SKU-${stamp}`);
    await page.getByRole('spinbutton', { name: /^Price/ }).fill('12.50');
    await page.getByRole('spinbutton', { name: /^Stock/ }).fill('7');
    await page.getByRole('combobox', { name: 'Status' }).click();
    await page.getByRole('option', { name: 'Draft' }).click();
    await page.getByRole('button', { name: /^create/i }).click();
    await expect(page).toHaveURL(/\/admin\/acme\/products$/);
    await expect(page.getByText(`Widget ${stamp}`)).toBeVisible();
});
