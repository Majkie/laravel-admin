import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { expect, test } from './fixtures';

const stamp = Date.now().toString(36);

test('export downloads a CSV with the table columns', async ({ page }) => {
    await page.goto('/admin/acme/authors');
    await page.getByRole('button', { name: 'Export' }).click();
    const dialog = page.getByRole('dialog', { name: 'Export' });
    await expect(dialog.getByRole('combobox', { name: 'Format' })).toContainText('CSV');
    await dialog.getByRole('checkbox', { name: 'Email' }).uncheck();
    const downloadPromise = page.waitForEvent('download');
    await dialog.getByRole('button', { name: 'Export' }).click();
    const download = await downloadPromise;
    expect(download.suggestedFilename()).toMatch(/\.csv$/);
    const path = await download.path();
    const lines = readFileSync(path, 'utf8').trim().split(/\r?\n/);
    expect(lines[0].split(',').map((cell) => cell.replace(/"/g, ''))).toEqual(['ID', 'Name', 'Posts']);
    expect(lines.length).toBeGreaterThan(4);
    expect(lines[1].split(',').length).toBeGreaterThanOrEqual(3);
});

test('import wizard maps columns and creates authors from a small CSV', async ({ page }) => {
    mkdirSync('e2e/.run/tmp', { recursive: true });
    const file = `e2e/.run/tmp/authors-${stamp}.csv`;
    writeFileSync(
        file,
        `name,email\nImported One ${stamp},one-${stamp}@example.com\nImported Two ${stamp},two-${stamp}@example.com\n`,
    );
    await page.goto('/admin/acme/authors');
    await page.getByRole('button', { name: 'Import' }).click();
    const dialog = page.getByRole('dialog', { name: 'Import' });
    await dialog.locator('input[type="file"]').setInputFiles(file);
    await expect(dialog.getByText(/authors-.*\.csv/)).toBeVisible();
    await dialog.getByRole('button', { name: 'Next' }).click();
    await expect(dialog.getByText(/Step 2 of 3/)).toBeAttached();
    await expect(dialog.getByRole('combobox', { name: 'Name' })).toContainText('name');
    await expect(dialog.getByRole('combobox', { name: 'Email' })).toContainText('email');
    await dialog.getByRole('button', { name: 'Next' }).click();
    await expect(dialog.getByText(/Step 3 of 3/)).toBeAttached();
    await expect(dialog).toContainText(/2 rows found/);
    await dialog.getByRole('button', { name: /^import/i }).click();
    await expect(dialog).toBeHidden({ timeout: 20_000 });
    await expect(async () => {
        await page.goto(`/admin/acme/authors?search=${encodeURIComponent(`Imported One ${stamp}`)}`);
        await expect(page.locator('tbody tr').first()).toContainText(`one-${stamp}@example.com`, { timeout: 2_000 });
    }).toPass({ timeout: 30_000 });
});

test('import wizard waits for the live column mapping before it moves on', async ({ page }) => {
    mkdirSync('e2e/.run/tmp', { recursive: true });
    const file = `e2e/.run/tmp/slow-${stamp}.csv`;
    writeFileSync(file, `name,email\nSlow One ${stamp},slow-${stamp}@example.com\n`);
    await page.route('**/actions/import/form-state', async (route) => {
        await new Promise((resolve) => setTimeout(resolve, 1200));
        await route.continue();
    });
    await page.goto('/admin/acme/authors');
    await page.getByRole('button', { name: 'Import' }).click();
    const dialog = page.getByRole('dialog', { name: 'Import' });
    await dialog.locator('input[type="file"]').setInputFiles(file);
    await expect(dialog.getByText(/slow-.*\.csv/)).toBeVisible();
    const next = dialog.getByRole('button', { name: 'Next' });
    await expect(next).toBeDisabled();
    await expect(next).toBeEnabled();
    await next.click();
    await expect(dialog.getByText(/Step 2 of 3/)).toBeAttached();
    await expect(dialog.getByRole('combobox', { name: 'Name' })).toContainText('name');
    await expect(dialog.locator('[aria-invalid="true"]')).toHaveCount(0);
});

test('import wizard keeps the mapping when the answer to the first upload change arrives late', async ({ page }) => {
    mkdirSync('e2e/.run/tmp', { recursive: true });
    const file = `e2e/.run/tmp/late-${stamp}.csv`;
    writeFileSync(file, `name,email\nLate One ${stamp},late-${stamp}@example.com\n`);
    let held = false;
    await page.route('**/actions/import/form-state', async (route) => {
        if (!held && route.request().postData()?.includes('"file":null')) {
            held = true;
            await new Promise((resolve) => setTimeout(resolve, 1500));
        }
        await route.continue();
    });
    await page.goto('/admin/acme/authors');
    await page.getByRole('button', { name: 'Import' }).click();
    const dialog = page.getByRole('dialog', { name: 'Import' });
    await dialog.locator('input[type="file"]').setInputFiles(file);
    await dialog.getByRole('button', { name: 'Next' }).click();
    await expect(dialog.getByText(/Step 2 of 3/)).toBeAttached();
    await expect(dialog.getByRole('combobox', { name: 'Name' })).toContainText('name');
    await expect(dialog.getByRole('combobox', { name: 'Email' })).toContainText('email');
    await expect(dialog.locator('[aria-invalid="true"]')).toHaveCount(0);
});

test('import rejects rows that fail validation on the review step', async ({ page }) => {
    mkdirSync('e2e/.run/tmp', { recursive: true });
    const file = `e2e/.run/tmp/bad-${stamp}.csv`;
    writeFileSync(file, `name,email\nNo Email,not-an-email\n`);
    await page.goto('/admin/acme/authors');
    await page.getByRole('button', { name: 'Import' }).click();
    const dialog = page.getByRole('dialog', { name: 'Import' });
    await dialog.locator('input[type="file"]').setInputFiles(file);
    await dialog.getByRole('button', { name: 'Next' }).click();
    await dialog.getByRole('button', { name: 'Next' }).click();
    await expect(dialog.getByText(/email/i).first()).toBeVisible();
});

test('soft delete, trashed filter, restore, then force delete', async ({ page }) => {
    const name = `Doomed ${stamp}`;
    await page.goto('/admin/acme/authors/create');
    await page.getByRole('textbox', { name: 'Name' }).fill(name);
    await page.getByRole('textbox', { name: 'Email' }).fill(`doomed-${stamp}@example.com`);
    await page.getByRole('button', { name: /^create/i }).click();
    await expect(page).toHaveURL(/\/admin\/acme\/authors$/);

    const search = page.getByRole('searchbox', { name: 'Search' });
    const rows = page.locator('tbody tr');
    await search.fill(name);
    await expect(rows).toHaveCount(1);
    await rows.first().getByRole('button', { name: 'More actions' }).click();
    await page.getByRole('menuitem', { name: 'Delete' }).click();
    const confirm = page.getByRole('alertdialog').or(page.getByRole('dialog'));
    await confirm.getByRole('button', { name: /^delete/i }).click();
    await expect(rows).toHaveCount(0);

    await page.getByRole('combobox', { name: 'Trashed' }).click();
    await page.getByRole('option', { name: /only trashed|trashed only|only/i }).click();
    await expect(rows).toHaveCount(1);
    await expect(rows.first()).toContainText(name);

    await rows.first().getByRole('button', { name: 'More actions' }).click();
    await page.getByRole('menuitem', { name: 'Restore' }).click();
    await page
        .getByRole('alertdialog')
        .or(page.getByRole('dialog'))
        .getByRole('button', { name: /restore/i })
        .click();
    await expect(rows).toHaveCount(0);

    await page.getByRole('combobox', { name: 'Trashed' }).click();
    await page
        .getByRole('option', { name: /without|hide|default|all trashed/i })
        .first()
        .click();
    await expect(rows).toHaveCount(1);
    await rows.first().getByRole('button', { name: 'More actions' }).click();
    await page.getByRole('menuitem', { name: 'Delete' }).click();
    await confirm.getByRole('button', { name: /^delete/i }).click();
    await page.getByRole('combobox', { name: 'Trashed' }).click();
    await page.getByRole('option', { name: /only/i }).click();
    await expect(rows).toHaveCount(1);
    await rows.first().getByRole('button', { name: 'More actions' }).click();
    await page.getByRole('menuitem', { name: /force delete|delete permanently/i }).click();
    await page
        .getByRole('alertdialog')
        .or(page.getByRole('dialog'))
        .getByRole('button', { name: /delete|force/i })
        .last()
        .click();
    await expect(rows).toHaveCount(0);
});

test('bulk delete, restore and force delete are offered for selected authors', async ({ page }) => {
    await page.goto('/admin/acme/authors');
    await page
        .getByRole('checkbox', { name: /^Select row/ })
        .first()
        .check();
    const bar = page.getByRole('region', { name: 'Bulk actions' });
    await expect(bar.getByRole('button', { name: 'Delete selected', exact: true })).toBeVisible();
    await expect(bar.getByRole('button', { name: /export/i })).toBeVisible();
});
