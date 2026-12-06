import { expect, test } from './fixtures';

const rows = (page: import('@playwright/test').Page) => page.locator('tbody tr');
const ids = async (page: import('@playwright/test').Page) =>
    rows(page).evaluateAll((trs) =>
        trs.slice(0, 4).map((tr) => tr.querySelector('[aria-label^="Select row"]')?.getAttribute('aria-label') ?? ''),
    );

test.beforeEach(async ({ page }) => {
    await page.goto('/admin/acme/posts');
    await expect(rows(page).first()).toBeVisible();
});

test('saved views can be created, switched to and deleted', async ({ page }) => {
    await page.getByRole('button', { name: 'Drafts', exact: true }).click();
    await expect(page).toHaveURL(/status|view|filter/);
    await page.getByRole('navigation', { name: 'Table views' }).getByRole('button', { name: 'Save view' }).click();
    const dialog = page.getByRole('dialog');
    await dialog.getByRole('textbox', { name: 'Name' }).fill('My e2e view');
    await dialog.getByRole('button', { name: 'Save view' }).click();
    const views = page.getByRole('navigation', { name: 'Table views' });
    await expect(views.getByRole('button', { name: 'My e2e view', exact: true })).toBeVisible();
    await views.getByRole('button', { name: 'All', exact: true }).click();
    await views.getByRole('button', { name: 'My e2e view', exact: true }).first().click();
    await expect(views.getByRole('button', { name: 'My e2e view', exact: true }).first()).toHaveAttribute(
        'aria-current',
        'page',
    );
    await views.getByRole('button', { name: 'Options for My e2e view' }).click();
    await page.getByRole('menuitem', { name: /delete/i }).click();
    const confirm = page.getByRole('alertdialog').or(page.getByRole('dialog'));
    if (await confirm.isVisible().catch(() => false)) await confirm.getByRole('button', { name: /delete/i }).click();
    await expect(views.getByRole('button', { name: 'My e2e view', exact: true })).toHaveCount(0);
});

test('rows reorder with the keyboard and the order persists', async ({ page }) => {
    await page.getByRole('button', { name: 'Reorder', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Done reordering' })).toBeVisible();
    const before = await ids(page);
    const handle = rows(page)
        .first()
        .getByRole('button', { name: /^Reorder \d+$/ });
    await handle.focus();
    await page.keyboard.press('Space');
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('Space');
    await expect.poll(() => ids(page)).not.toEqual(before);
    const after = await ids(page);
    expect(after.slice(0, 2)).toEqual([before[1], before[0]]);
    await page.getByRole('button', { name: 'Done reordering' }).click();
    await page.reload();
    const enter = page.getByRole('button', { name: 'Reorder', exact: true });
    if (await enter.count()) await enter.click();
    await expect(page.getByRole('button', { name: 'Done reordering' })).toBeVisible();
    await expect.poll(() => ids(page)).toEqual(after);
});

test('a row action with a form opens a modal and saves', async ({ page }) => {
    const row = rows(page).first();
    await row.getByRole('button', { name: 'More actions' }).click();
    await page.getByRole('menuitem', { name: 'Change status' }).click();
    const dialog = page.getByRole('dialog', { name: 'Change status' });
    await expect(dialog).toBeVisible();
    await dialog.getByRole('combobox', { name: 'Status' }).click();
    await page.getByRole('option', { name: 'Draft' }).click();
    await dialog.getByRole('button', { name: 'Save status' }).click();
    await expect(page.getByText('Status changed.')).toBeVisible();
    await expect(dialog).toBeHidden();
});

test('the location action cascades city options from the country', async ({ page }) => {
    await rows(page).first().getByRole('button', { name: 'More actions' }).click();
    await page.getByRole('menuitem', { name: 'Change location' }).click();
    const dialog = page.getByRole('dialog', { name: 'Change location' });
    await dialog.getByRole('combobox', { name: 'Country' }).click();
    await page.getByRole('option', { name: 'Belgium' }).click();
    await dialog.getByRole('combobox', { name: 'City' }).click();
    await expect(page.getByRole('option', { name: 'Brussels' })).toBeVisible();
    await expect(page.getByRole('option', { name: 'Amsterdam' })).toHaveCount(0);
    await page.getByRole('option', { name: 'Brussels' }).click();
    await dialog.getByRole('button', { name: 'Save location' }).click();
    await expect(page.getByText('Location changed.')).toBeVisible();
});

test('a draft can be published with a confirmation and notifies the bell', async ({ page }) => {
    await page.getByRole('button', { name: 'Drafts', exact: true }).click();
    const row = rows(page).first();
    await expect(row).toContainText('draft');
    await row.getByRole('button', { name: 'More actions' }).click();
    await page.getByRole('menuitem', { name: 'Publish' }).click();
    const dialog = page.getByRole('alertdialog').or(page.getByRole('dialog'));
    await expect(dialog).toContainText('The post goes live right away.');
    await dialog
        .getByRole('button', { name: /confirm|publish|yes/i })
        .last()
        .click();
    await expect(page.getByText('Post published').first()).toBeVisible();
});

test('the featured toggle column saves inline and is disabled for drafts', async ({ page }) => {
    await page.getByRole('button', { name: 'Drafts', exact: true }).click();
    await expect(rows(page).first()).toContainText('draft');
    await expect(rows(page).first().getByRole('switch')).toBeDisabled();
    await page.getByRole('button', { name: 'Published', exact: true }).click();
    const toggle = rows(page).first().getByRole('switch');
    await expect(toggle).toBeEnabled();
    const was = await toggle.getAttribute('aria-checked');
    await toggle.click();
    await expect(toggle).toHaveAttribute('aria-checked', was === 'true' ? 'false' : 'true');
    await page.reload();
    await page.getByRole('button', { name: 'Published', exact: true }).click();
    await expect(rows(page).first().getByRole('switch')).toHaveAttribute(
        'aria-checked',
        was === 'true' ? 'false' : 'true',
    );
});

test('a form action honours confirm_label on its submit button', async ({ page }) => {
    await rows(page).first().getByRole('button', { name: 'More actions' }).click();
    await page.getByRole('menuitem', { name: 'Change status' }).click();
    await expect(
        page.getByRole('dialog', { name: 'Change status' }).getByRole('button', { name: 'Save status' }),
    ).toBeVisible();
});
