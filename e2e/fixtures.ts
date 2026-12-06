import AxeBuilder from '@axe-core/playwright';
import { expect, test as base, type Page } from '@playwright/test';

export type Theme = 'light' | 'dark';

type Guard = { allow: (pattern: RegExp) => void };

export const test = base.extend<{ theme: Theme; guard: Guard; page: Page }>({
    theme: ['light', { option: true }],
    // Playwright requires the first argument to be a destructuring pattern.
    // eslint-disable-next-line no-empty-pattern
    guard: async ({}, use) => {
        await use({ allow: () => undefined });
    },
    page: async ({ page, theme }, use, testInfo) => {
        const problems: string[] = [];
        const allowed: RegExp[] = [/Couldn't load preload assets/];
        const record = (message: string) => {
            if (!allowed.some((pattern) => pattern.test(message))) problems.push(message);
        };
        (page as Page & { allow?: (pattern: RegExp) => void }).allow = (pattern) => allowed.push(pattern);

        await page.emulateMedia({ reducedMotion: 'reduce' });
        await page.addInitScript((value) => {
            try {
                if (!localStorage.getItem('admin-theme')) localStorage.setItem('admin-theme', value);
            } catch {}
        }, theme);
        await page.route(/^https:\/\/(?!127\.0\.0\.1)/, (route) =>
            route.fulfill({
                status: 200,
                body: '',
                headers: { 'access-control-allow-origin': '*' },
                contentType: route.request().resourceType() === 'stylesheet' ? 'text/css' : 'text/plain',
            }),
        );

        page.on('console', (message) => {
            if (message.type() === 'error' || message.type() === 'warning') {
                record(`console.${message.type()}: ${message.text()} @ ${message.location().url}`);
            }
        });
        page.on('pageerror', (error) => record(`pageerror: ${error.message}`));
        page.on('requestfailed', (request) => {
            const failure = request.failure()?.errorText ?? '';
            if (/ERR_ABORTED/.test(failure)) return;
            record(`requestfailed: ${request.method()} ${request.url()} ${failure}`);
        });
        page.on('response', (response) => {
            if (response.status() >= 400 && response.url().startsWith('http://127.0.0.1')) {
                record(`http ${response.status()}: ${response.request().method()} ${response.url()}`);
            }
        });

        await use(page);

        if (testInfo.status === 'passed' || testInfo.status === 'failed') {
            expect.soft(problems, 'browser console / network problems').toEqual([]);
        }
    },
});

export { expect };

export function allow(page: Page, pattern: RegExp) {
    (page as Page & { allow: (pattern: RegExp) => void }).allow(pattern);
}

export async function login(page: Page, email = 'admin@example.com', password = 'password') {
    await page.goto('/admin/login');
    await page.getByLabel('Email').fill(email);
    await page.getByLabel('Password', { exact: true }).fill(password);
    await page.getByRole('button', { name: /sign in|log in/i }).click();
}

export async function settleAnimations(page: Page) {
    await page.evaluate(() => Promise.allSettled(document.getAnimations().map((animation) => animation.finished)));
}

export async function expectNoSeriousA11y(page: Page, label: string, disabledRules: string[] = []) {
    await settleAnimations(page);
    const results = await new AxeBuilder({ page })
        .withTags(['wcag2a', 'wcag2aa'])
        .disableRules(disabledRules)
        .analyze();
    const serious = results.violations
        .filter((violation) => violation.impact === 'serious' || violation.impact === 'critical')
        .map(
            (violation) =>
                `${violation.id} (${violation.impact}): ${violation.nodes.length} node(s), e.g. ${violation.nodes[0]?.target.join(' ')} :: ${violation.nodes[0]?.html.slice(0, 160)} :: ${violation.nodes[0]?.any[0]?.message ?? ''}`,
        );
    expect(serious, `axe violations on ${label}`).toEqual([]);
}

export async function settle(page: Page) {
    await page.waitForLoadState('networkidle');
}
