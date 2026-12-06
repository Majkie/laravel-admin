import { mkdirSync } from 'node:fs';
import { expect, expectNoSeriousA11y, test, type Theme } from './fixtures';

const viewports = {
    desktop: { width: 1280, height: 800 },
    mobile: { width: 375, height: 812 },
};

const pages: { name: string; url: string; ready: string | RegExp; axe?: boolean }[] = [
    { name: 'dashboard', url: '/admin/acme', ready: 'Dashboard', axe: true },
    { name: 'posts-index', url: '/admin/acme/posts', ready: 'Posts', axe: true },
    { name: 'posts-create', url: '/admin/acme/posts/create', ready: 'New post', axe: true },
    { name: 'posts-view', url: '/admin/acme/posts/47', ready: /.+/, axe: true },
    { name: 'posts-edit', url: '/admin/acme/posts/46/edit', ready: /.+/ },
    { name: 'authors', url: '/admin/acme/authors', ready: 'Authors' },
    { name: 'country-relations', url: '/admin/acme/countries/1', ready: 'Netherlands' },
    { name: 'products-create', url: '/admin/acme/products/create', ready: 'New product' },
    { name: 'access-tokens', url: '/admin/acme/access-tokens', ready: 'Access tokens' },
    { name: 'activity', url: '/admin/acme/activity', ready: 'Activity' },
    { name: 'settings', url: '/admin/acme/settings/general', ready: /.+/ },
    { name: 'team-settings', url: '/admin/acme/profile', ready: 'Edit team' },
    { name: 'profile', url: '/admin/profile', ready: 'Profile' },
    { name: 'portal', url: '/app', ready: 'Dashboard' },
];

const rawKey =
    /(?<![\w./@-])(?:auth|table|common|action|form|nav|tenant|import|export|relation|delete|notifications|filter)\.[a-z_]{3,}(?![\w@-])/;

mkdirSync('e2e/screenshots', { recursive: true });

for (const [viewportName, viewport] of Object.entries(viewports)) {
    for (const theme of ['light', 'dark'] as Theme[]) {
        test.describe(`${theme} ${viewportName}`, () => {
            test.use({ viewport, theme });

            for (const entry of pages) {
                test(`${entry.name} renders cleanly`, async ({ page }) => {
                    await page.goto(entry.url);
                    await expect(page.getByRole('heading', { level: 1 }).first()).toBeVisible();
                    await page.waitForLoadState('networkidle');
                    await expect(page.locator('html')).toHaveClass(theme === 'dark' ? /dark/ : /light/);

                    const text = await page.locator('body').innerText();
                    expect(text.match(rawKey)?.[0], 'untranslated message key on the page').toBeUndefined();

                    const overflow = await page.evaluate(
                        () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
                    );
                    expect(overflow, 'page scrolls horizontally').toBeLessThanOrEqual(1);

                    await page.screenshot({
                        path: `e2e/screenshots/${theme}-${viewportName}-${entry.name}.png`,
                        fullPage: true,
                    });
                    if (entry.axe) await expectNoSeriousA11y(page, `${entry.name} (${theme} ${viewportName})`);
                });
            }
        });

        test.describe(`${theme} ${viewportName} guest`, () => {
            test.use({ viewport, theme, storageState: { cookies: [], origins: [] } });

            for (const [name, url] of [
                ['login', '/admin/login'],
                ['forgot-password', '/admin/forgot-password'],
            ]) {
                test(`${name} renders cleanly`, async ({ page }) => {
                    await page.goto(url);
                    await expect(page.getByRole('heading', { level: 1 }).first()).toBeVisible();
                    await page.waitForLoadState('networkidle');
                    const text = await page.locator('body').innerText();
                    expect(text.match(rawKey)?.[0], 'untranslated message key on the page').toBeUndefined();
                    await page.screenshot({
                        path: `e2e/screenshots/${theme}-${viewportName}-${name}.png`,
                        fullPage: true,
                    });
                    await expectNoSeriousA11y(page, `${name} (${theme} ${viewportName})`);
                });
            }
        });
    }
}
