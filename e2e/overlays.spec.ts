import type { Page } from '@playwright/test';
import { expect, expectNoSeriousA11y, settleAnimations, test, type Theme } from './fixtures';

type Overlay = {
    name: string;
    url: string;
    open: (page: Page) => Promise<void>;
    ready: (page: Page) => ReturnType<Page['locator']>;
};

const overlays: Overlay[] = [
    {
        name: 'user-menu',
        url: '/admin/acme/posts',
        open: (page) => page.getByRole('button', { name: /admin@example.com/ }).click(),
        ready: (page) => page.getByRole('menu'),
    },
    {
        name: 'tenant-menu',
        url: '/admin/acme/posts',
        open: (page) => page.getByRole('button', { name: 'Switch tenant' }).click(),
        ready: (page) => page.getByRole('menu'),
    },
    {
        name: 'columns-menu',
        url: '/admin/acme/posts',
        open: (page) => page.getByRole('button', { name: 'Columns' }).click(),
        ready: (page) => page.getByRole('menu'),
    },
    {
        name: 'date-range-filter',
        url: '/admin/acme/posts',
        open: (page) => page.locator('button[aria-label="Created"]').click(),
        ready: (page) => page.getByRole('dialog'),
    },
    {
        name: 'query-builder',
        url: '/admin/acme/posts',
        open: (page) => page.getByRole('button', { name: 'Advanced' }).click(),
        ready: (page) => page.getByRole('dialog'),
    },
    {
        name: 'select-filter',
        url: '/admin/acme/posts',
        open: (page) => page.getByRole('combobox', { name: 'Status' }).click(),
        ready: (page) => page.getByRole('listbox'),
    },
    {
        name: 'save-view',
        url: '/admin/acme/posts',
        open: (page) => page.getByRole('button', { name: 'Save view' }).click(),
        ready: (page) => page.getByRole('dialog'),
    },
    {
        name: 'row-actions',
        url: '/admin/acme/posts',
        open: (page) => page.locator('tbody tr').first().getByRole('button', { name: 'More actions' }).click(),
        ready: (page) => page.getByRole('menu'),
    },
    {
        name: 'action-modal',
        url: '/admin/acme/posts',
        open: async (page) => {
            await page.locator('tbody tr').first().getByRole('button', { name: 'More actions' }).click();
            await page.getByRole('menuitem', { name: 'Change location' }).click();
        },
        ready: (page) => page.getByRole('dialog', { name: 'Change location' }),
    },
    {
        name: 'bulk-bar',
        url: '/admin/acme/posts',
        open: (page) =>
            page
                .getByRole('checkbox', { name: /^Select row/ })
                .first()
                .check(),
        ready: (page) => page.getByRole('region', { name: 'Bulk actions' }),
    },
    {
        name: 'command-palette',
        url: '/admin/acme',
        open: (page) => page.getByRole('button', { name: /^Search/ }).click(),
        ready: (page) => page.getByRole('dialog', { name: 'Search' }),
    },
    {
        name: 'notifications',
        url: '/admin/acme',
        open: (page) => page.getByRole('button', { name: /^Notifications/ }).click(),
        ready: (page) => page.getByRole('dialog').filter({ has: page.getByRole('heading', { name: 'Notifications' }) }),
    },
    {
        name: 'export-dialog',
        url: '/admin/acme/authors',
        open: (page) => page.getByRole('button', { name: 'Export' }).click(),
        ready: (page) => page.getByRole('dialog', { name: 'Export' }),
    },
    {
        name: 'import-dialog',
        url: '/admin/acme/authors',
        open: (page) => page.getByRole('button', { name: 'Import' }).click(),
        ready: (page) => page.getByRole('dialog', { name: 'Import' }),
    },
    {
        name: 'new-token-dialog',
        url: '/admin/acme/access-tokens',
        open: (page) => page.getByRole('button', { name: 'New token' }).first().click(),
        ready: (page) => page.getByRole('dialog', { name: 'New access token' }),
    },
    {
        name: 'create-option-dialog',
        url: '/admin/acme/posts/create',
        open: async (page) => {
            await page.getByRole('combobox', { name: 'Author (optional)' }).click();
            await page.getByRole('option', { name: 'Create author' }).click();
        },
        ready: (page) => page.getByRole('dialog'),
    },
    {
        name: 'author-select',
        url: '/admin/acme/posts/create',
        open: (page) => page.getByRole('combobox', { name: 'Author (optional)' }).click(),
        ready: (page) => page.getByRole('listbox'),
    },
];

for (const theme of ['light', 'dark'] as Theme[]) {
    test.describe(`overlays in ${theme} mode`, () => {
        test.use({ theme });

        for (const overlay of overlays) {
            test(`${overlay.name} is accessible and readable`, async ({ page }) => {
                await page.goto(overlay.url);
                await page.waitForLoadState('networkidle');
                await overlay.open(page);
                await expect(overlay.ready(page).first()).toBeVisible();
                await settleAnimations(page);
                await page.screenshot({ path: `e2e/screenshots/overlay-${theme}-${overlay.name}.png` });
                await expectNoSeriousA11y(page, `${overlay.name} (${theme})`, ['aria-hidden-focus']);
            });
        }
    });
}
