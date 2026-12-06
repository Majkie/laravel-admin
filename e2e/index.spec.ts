import { expect, test } from './fixtures';

const rows = (page: import('@playwright/test').Page) => page.locator('tbody tr');

test.beforeEach(async ({ page }) => {
    await page.goto('/admin/acme/posts');
    await expect(rows(page).first()).toBeVisible();
});

test('lists posts with stats widgets and a navigation badge', async ({ page }) => {
    await expect(page.getByRole('heading', { name: 'Posts', level: 1 })).toBeVisible();
    await expect(page.getByText('Drafts', { exact: true }).first()).toBeVisible();
    await expect(rows(page)).toHaveCount(await rows(page).count());
    expect(await rows(page).count()).toBeGreaterThan(5);
});

test('search narrows the rows and can be cleared', async ({ page }) => {
    const firstTitle = (await rows(page).first().getByRole('cell').nth(2).innerText()).trim().replace(/…$/, '');
    const word = firstTitle.split(' ')[0];
    await page.getByRole('searchbox', { name: 'Search' }).fill(word);
    await expect(page).toHaveURL(/search=/);
    await expect(rows(page).first()).toContainText(word);
    await page.getByRole('searchbox', { name: 'Search' }).fill('zzzznomatch');
    await expect(page.getByText(/no .* found|nothing|no results|no records/i).first()).toBeVisible();
    await page.getByRole('searchbox', { name: 'Search' }).fill('');
    await expect(rows(page).first()).toBeVisible();
    await expect(page).not.toHaveURL(/search=/);
});

test('sorting by a column toggles direction', async ({ page }) => {
    const id = page.getByRole('columnheader', { name: 'ID' });
    await id.getByRole('button').click();
    await expect(page).toHaveURL(/sort=/);
    await expect(id).toHaveAttribute('aria-sort', /ascending|descending/);
    const first = await rows(page).first().getByRole('cell').nth(1).innerText();
    await id.getByRole('button').click();
    await expect(id).toHaveAttribute('aria-sort', /ascending|descending/);
    await expect.poll(async () => rows(page).first().getByRole('cell').nth(1).innerText()).not.toBe(first);
});

test('select filter, date range filter and clearing', async ({ page }) => {
    await page.getByRole('combobox', { name: 'Status' }).click();
    await page.getByRole('option', { name: 'Draft' }).click();
    await expect(page).toHaveURL(/status/);
    await expect(rows(page).first()).toContainText('draft');
    for (const row of await rows(page).all()) await expect(row).not.toContainText('published');

    await page.locator('button[aria-label="Created"]').click();
    await page.getByRole('button', { name: 'Last month' }).click();
    await expect(page).toHaveURL(/created_at/);
    await expect(page.getByText(/no .* found|nothing|no results|no records/i).first()).toBeVisible();
});

test('custom date range applies', async ({ page }) => {
    await page.locator('button[aria-label="Created"]').click();
    const calendar = page.locator('[data-slot="calendar"]');
    const days = calendar.locator('td:not([data-outside]) button');
    await calendar.getByRole('button', { name: /previous month/i }).click();
    await days.first().click();
    await calendar.getByRole('button', { name: /next month/i }).click();
    await calendar.getByRole('button', { name: /next month/i }).click();
    await days.last().click();
    await page.getByRole('button', { name: 'Apply' }).click();
    await expect(page).toHaveURL(/created_at/);
    await expect(rows(page).first()).toBeVisible();
});

test('query builder filters by a condition', async ({ page }) => {
    await page.getByRole('button', { name: 'Advanced' }).click();
    const dialog = page.getByRole('dialog');
    await dialog.getByRole('textbox', { name: 'Value' }).fill('zzzznomatch');
    await dialog.getByRole('button', { name: 'Apply' }).click();
    await expect(page.getByText(/no .* found|nothing|no results|no records/i).first()).toBeVisible();
    await page.getByRole('button', { name: 'Advanced' }).click();
    await page.getByRole('dialog').getByRole('button', { name: 'Clear' }).click();
    await expect(rows(page).first()).toBeVisible();
});

test('pagination moves between pages', async ({ page }) => {
    const first = await rows(page).first().innerText();
    await page.getByRole('navigation', { name: 'Pagination' }).getByRole('link', { name: 'Page 2' }).click();
    await expect(page).toHaveURL(/page=2/);
    await expect.poll(async () => rows(page).first().innerText()).not.toBe(first);
    await expect(
        page.getByRole('navigation', { name: 'Pagination' }).getByRole('link', { name: 'Page 2' }),
    ).toHaveAttribute('aria-current', 'page');
});

test('columns can be toggled', async ({ page }) => {
    await expect(page.getByRole('columnheader', { name: 'Created' })).toBeVisible();
    await page.getByRole('button', { name: 'Columns' }).click();
    await page.getByRole('menuitemcheckbox', { name: 'Created' }).click();
    await page.keyboard.press('Escape');
    await expect(page.getByRole('columnheader', { name: 'Created' })).toHaveCount(0);
    await page.getByRole('button', { name: 'Columns' }).click();
    await page.getByRole('menuitemcheckbox', { name: 'Updated' }).click();
    await page.keyboard.press('Escape');
    await expect(page.getByRole('columnheader', { name: 'Updated' })).toBeVisible();
    await page.getByRole('button', { name: 'Columns' }).click();
    await page.getByRole('menuitemcheckbox', { name: 'Created' }).click();
    await page.getByRole('menuitemcheckbox', { name: 'Updated' }).click();
    await page.keyboard.press('Escape');
});

test('rows can be grouped', async ({ page }) => {
    await page.getByRole('combobox', { name: 'Group by' }).click();
    await page.getByRole('option', { name: /status/i }).click();
    await expect(page).toHaveURL(/group/);
    await expect(
        page
            .locator('tbody')
            .getByText(/^(draft|published|Draft|Published)\b/)
            .first(),
    ).toBeVisible();
});

test('summary footer shows page and total aggregates', async ({ page }) => {
    const footer = page.locator('tfoot');
    await expect(footer).toContainText(/this page/i);
    await expect(footer).toContainText(/all rows/i);
    await expect(footer).toContainText('Max');
});

test('header checkbox is indeterminate with a partial selection and the bulk bar appears', async ({ page }) => {
    const header = page.getByRole('checkbox', { name: 'Select all rows on this page' });
    await expect(header).not.toBeChecked();
    await page
        .getByRole('checkbox', { name: /^Select row/ })
        .first()
        .check();
    await expect(header).toBeChecked({ indeterminate: true });
    await expect(page.getByRole('region', { name: 'Bulk actions' })).toContainText('1 selected');
    await header.check();
    await expect(header).toBeChecked();
    await expect(page.getByRole('region', { name: 'Bulk actions' })).toContainText(/\d+ selected/);
    await page.getByRole('button', { name: 'Clear selection' }).click();
    await expect(header).not.toBeChecked();
    await expect(page.getByRole('region', { name: 'Bulk actions' })).toHaveCount(0);
});

test('bulk action assigns an author through its dialog', async ({ page }) => {
    await page
        .getByRole('checkbox', { name: /^Select row/ })
        .nth(0)
        .check();
    await page
        .getByRole('checkbox', { name: /^Select row/ })
        .nth(1)
        .check();
    await page.getByRole('button', { name: 'Assign author' }).click();
    const dialog = page.getByRole('dialog');
    await expect(dialog).toBeVisible();
    await dialog.getByRole('combobox', { name: 'Author' }).click();
    await page.getByRole('option').first().click();
    await dialog.getByRole('button', { name: 'Assign' }).click();
    await expect(page.getByText('Author assigned.')).toBeVisible();
});

test('the actions and selection columns stay pinned while a wide table scrolls', async ({ page }) => {
    const container = page.locator('[data-slot="table-container"]').first();
    const scrollable = await container.evaluate((element) => element.scrollWidth - element.clientWidth);
    expect(scrollable).toBeGreaterThan(0);
    const inside = async (cell: import('@playwright/test').Locator) => {
        const [box, frame] = await Promise.all([cell.boundingBox(), container.boundingBox()]);
        expect(box!.x).toBeGreaterThanOrEqual(frame!.x - 1);
        expect(box!.x + box!.width).toBeLessThanOrEqual(frame!.x + frame!.width + 1);
    };
    const actions = rows(page).first().locator('td').last();
    const select = rows(page).first().locator('td').first();
    await inside(actions);
    await inside(select);
    await expect(container).toHaveAttribute('data-can-scroll-end', '');
    expect(await actions.evaluate((cell) => getComputedStyle(cell).boxShadow)).not.toBe('none');
    await container.evaluate((element) => {
        element.scrollLeft = element.scrollWidth;
    });
    await inside(actions);
    await inside(select);
    await expect(container).toHaveAttribute('data-can-scroll-start', '');
    expect(await select.evaluate((cell) => getComputedStyle(cell).boxShadow)).not.toBe('none');
    await expect(container).not.toHaveAttribute('data-can-scroll-end', '');
});

test('relationship filters show the chevron of a select', async ({ page }) => {
    for (const name of ['Author', 'Tag']) {
        await expect(
            page.getByRole('combobox', { name }).locator('xpath=..').locator('svg.lucide-chevron-down'),
        ).toBeVisible();
    }
});

test('the title counts its characters because the field asks for it', async ({ page }) => {
    await page.goto('/admin/acme/posts/create');
    await expect(page.getByText('0 / 255')).toBeVisible();
});

test('a filter chosen while a search is pending is built from the latest state', async ({ page }) => {
    await page.route('**/admin/acme/posts?*', async (route) => {
        await new Promise((resolve) => setTimeout(resolve, 700));
        await route.continue();
    });
    const search = page.getByRole('searchbox', { name: 'Search' });
    await search.fill('zzzznomatch');
    await expect(page.getByText(/no .* found|nothing|no results|no records/i).first()).toBeVisible();
    await search.fill('');
    await page.getByRole('combobox', { name: 'Status' }).click();
    await page.getByRole('option', { name: 'Published' }).click();
    await expect(rows(page).first()).toBeVisible();
    await expect(page).toHaveURL(/status\]?=published|status%5D=published/);
    await expect(page).not.toHaveURL(/search=/);
    await expect(search).toHaveValue('');
});

test('typing after a filter keeps both and the older response never wins', async ({ page }) => {
    await page.route('**/admin/acme/posts?*', async (route) => {
        const delay = route.request().url().includes('search=') ? 200 : 1200;
        await new Promise((resolve) => setTimeout(resolve, delay));
        await route.continue();
    });
    await page.getByRole('combobox', { name: 'Status' }).click();
    await page.getByRole('option', { name: 'Published' }).click();
    await page.getByRole('searchbox', { name: 'Search' }).fill('ut');
    await expect(page).toHaveURL(/search=ut/);
    await expect(page).toHaveURL(/status\]?=published|status%5D=published/);
    await page.waitForTimeout(1800);
    await expect(page).toHaveURL(/search=ut/);
    await expect(page).toHaveURL(/status\]?=published|status%5D=published/);
    await expect(page.getByRole('searchbox', { name: 'Search' })).toHaveValue('ut');
});
