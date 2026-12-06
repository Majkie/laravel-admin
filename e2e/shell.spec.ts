import { expect, test } from './fixtures';

const stamp = Date.now().toString(36);

test('the command palette finds pages and records and navigates with the keyboard', async ({ page }) => {
    await page.goto('/admin/acme');
    await page.keyboard.press('ControlOrMeta+k');
    const dialog = page.getByRole('dialog', { name: 'Search' });
    await expect(dialog).toBeVisible();
    await dialog.getByRole('combobox').fill('Authors');
    await expect(dialog.getByRole('option', { name: /Authors/ }).first()).toBeVisible();
    await page.keyboard.press('Enter');
    await expect(page).toHaveURL(/\/admin\/acme\/authors/);

    await page.getByRole('button', { name: /^Search/ }).click();
    await dialog.getByRole('combobox').fill('Eda');
    await expect(dialog.getByRole('listbox')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(dialog).toBeHidden();
});

test('global search finds a record by its title', async ({ page }) => {
    await page.goto('/admin/acme/posts');
    const title = (await page.locator('tbody tr').first().getByRole('cell').nth(2).innerText()).split(' ')[0];
    await page.getByRole('button', { name: /^Search/ }).click();
    const dialog = page.getByRole('dialog', { name: 'Search' });
    await dialog.getByRole('combobox').fill(title);
    await expect(dialog.getByRole('option').first()).toBeVisible();
});

test('the notifications bell lists, marks read and clears notifications', async ({ page }) => {
    await page.goto('/admin/acme/posts');
    await page.getByRole('button', { name: 'Drafts', exact: true }).click();
    const row = page.locator('tbody tr').first();
    await row.getByRole('button', { name: 'More actions' }).click();
    await page.getByRole('menuitem', { name: 'Publish' }).click();
    await page
        .getByRole('alertdialog')
        .or(page.getByRole('dialog'))
        .getByRole('button', { name: /confirm|publish|yes/i })
        .last()
        .click();
    await expect(page.getByText('Post published').first()).toBeVisible();

    await page.getByRole('button', { name: /^Notifications/ }).click();
    const panel = page.getByRole('dialog').filter({ has: page.getByRole('heading', { name: 'Notifications' }) });
    await expect(panel.getByText('Post published').first()).toBeVisible();
    await panel.getByRole('button', { name: 'Mark all read' }).click();
    await expect(panel.getByText('Unread')).toHaveCount(0);
    await panel.getByRole('button', { name: 'Clear all' }).click();
    await expect(panel.getByText('Post published')).toHaveCount(0);
});

test('the locale switcher translates the panel and Arabic flips the layout to RTL', async ({ page }) => {
    await page.goto('/admin/acme');
    await page.getByRole('button', { name: /admin@example.com/ }).click();
    await page.getByRole('menuitemradio', { name: 'Čeština' }).click();
    await expect(page.locator('html')).toHaveAttribute('lang', 'cs');
    await expect(page.getByRole('link', { name: 'Nástěnka' }).first()).toBeVisible();
    await page.goto('/admin/acme/posts');
    await expect(page.getByRole('link', { name: /^Nový záznam: / })).toBeVisible();
    await expect(
        page
            .getByRole('combobox')
            .filter({ hasText: /^Všechny: / })
            .first(),
    ).toBeVisible();
    await expect(page.getByText('Toggle Sidebar')).toHaveCount(0);
    await expect(page.getByText(/^New /)).toHaveCount(0);

    await page.getByRole('button', { name: /admin@example.com/ }).click();
    await page.getByRole('menuitemradio', { name: 'العربية' }).click();
    await expect(page.locator('html')).toHaveAttribute('dir', 'rtl');
    const sidebar = page.locator('[data-slot="sidebar-container"], [data-sidebar="sidebar"]').first();
    const box = await sidebar.boundingBox();
    const viewport = page.viewportSize()!;
    expect(box!.x + box!.width / 2).toBeGreaterThan(viewport.width / 2);
    await page.goto('/admin/acme/posts');
    const content = await page.locator('[data-slot="sidebar-inset"]').boundingBox();
    expect(content!.x).toBeLessThan(10);
    expect(content!.x + content!.width).toBeLessThan(box!.x + 2);
    const table = page.locator('[data-slot="table-container"]').first();
    const frame = await table.boundingBox();
    const actions = await page.locator('tbody tr').first().locator('td').last().boundingBox();
    expect(actions!.x).toBeGreaterThanOrEqual(frame!.x - 1);
    expect(actions!.x + actions!.width).toBeLessThanOrEqual(frame!.x + frame!.width + 1);
    expect(actions!.x + actions!.width / 2).toBeLessThan(frame!.x + frame!.width / 2);
    await page.setViewportSize({ width: 1024, height: 700 });
    const narrow = await page.locator('[data-slot="sidebar-container"]').boundingBox();
    expect(narrow!.x + narrow!.width).toBeGreaterThan(1020);
    await page.setViewportSize({ width: 1280, height: 800 });
    const overflow = await page.evaluate(
        () => document.documentElement.scrollWidth > document.documentElement.clientWidth,
    );
    expect(overflow).toBe(false);

    await page.getByRole('button', { name: /admin@example.com/ }).click();
    await page.getByRole('menuitemradio', { name: 'English' }).click();
    await expect(page.locator('html')).toHaveAttribute('dir', 'ltr');
});

test('the theme switcher applies dark mode and persists it', async ({ page }) => {
    await page.goto('/admin/acme');
    await page.getByRole('button', { name: /admin@example.com/ }).click();
    await page.getByRole('menuitemradio', { name: 'Dark' }).click();
    await expect(page.locator('html')).toHaveClass(/dark/);
    await page.reload();
    await expect(page.locator('html')).toHaveClass(/dark/);
    await page.getByRole('button', { name: /admin@example.com/ }).click();
    await page.getByRole('menuitemradio', { name: 'Light' }).click();
    await expect(page.locator('html')).not.toHaveClass(/dark/);
});

test('access tokens: create, reveal once, revoke', async ({ page }) => {
    await page.goto('/admin/acme/access-tokens');
    await page.getByRole('button', { name: 'New token' }).first().click();
    const dialog = page.getByRole('dialog', { name: 'New access token' });
    await dialog.getByRole('textbox', { name: 'Name' }).fill(`e2e ${stamp}`);
    await dialog.getByRole('button', { name: 'Create token' }).click();

    const secret = page
        .getByRole('dialog')
        .getByText(/^[A-Za-z0-9_|.-]{20,}$/)
        .first();
    await expect(secret).toBeVisible();
    const token = (await secret.innerText()).trim();
    expect(token.length).toBeGreaterThan(20);
    await page
        .getByRole('dialog')
        .getByRole('button', { name: /close|done/i })
        .first()
        .click();
    await expect(page.getByRole('dialog')).toBeHidden();

    await expect(page.getByText(`e2e ${stamp}`)).toBeVisible();
    await expect(page.getByText(token)).toHaveCount(0);
    await page.reload();
    await expect(page.getByText(token)).toHaveCount(0);

    const row = page
        .getByRole('row')
        .filter({ hasText: `e2e ${stamp}` })
        .or(page.getByRole('listitem').filter({ hasText: `e2e ${stamp}` }))
        .first();
    await row.getByRole('button', { name: /revoke/i }).click();
    await page.getByRole('alertdialog').or(page.getByRole('dialog')).getByRole('button', { name: 'Revoke' }).click();
    await expect(page.getByText(`e2e ${stamp}`)).toHaveCount(0);
});

test('the activity page lists changes made in the panel', async ({ page }) => {
    await page.goto('/admin/acme/activity');
    await expect(page.getByRole('heading', { name: 'Activity', level: 1 })).toBeVisible();
    await expect(page.locator('tbody tr').first()).toBeVisible();
    await page.getByRole('combobox', { name: 'Resource' }).click();
    await page.getByRole('option', { name: /posts/i }).first().click();
    await expect(page.locator('tbody tr').first()).toContainText(/posts/i);
});

test('the second panel loads with its own navigation and tenant-free URLs', async ({ page }) => {
    await page.goto('/app');
    await expect(page.getByRole('link', { name: 'Portal' })).toBeVisible();
    const nav = page.getByRole('navigation', { name: 'Main' });
    await expect(nav.getByRole('link', { name: 'Dashboard' })).toBeVisible();
    await expect(nav.getByRole('link', { name: 'System info' })).toBeVisible();
    await expect(nav.getByRole('link', { name: /^Tags/ })).toBeVisible();
    await expect(nav.getByRole('link', { name: 'Posts' })).toHaveCount(0);
    await expect(page.getByText('Version')).toBeVisible();
    await nav.getByRole('link', { name: 'System info' }).click();
    await expect(page).toHaveURL(/\/app\/system/);
    await expect(page.getByText(/environment/i).first()).toBeVisible();
    await nav.getByRole('link', { name: /^Tags/ }).click();
    await expect(page).toHaveURL(/\/app\/tags/);
    await expect(page.locator('tbody tr').first()).toBeVisible();
});

test('the reports pages from navigation and the settings form page render', async ({ page }) => {
    await page.goto('/admin/acme/settings/general');
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
    await page.goto('/admin/acme/settings/billing');
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
    await page.goto('/admin/acme');
    await page.getByRole('button', { name: 'Reports' }).click();
    await page.getByRole('link', { name: 'Traffic' }).click();
    await expect(page).toHaveURL(/traffic/);
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
});
