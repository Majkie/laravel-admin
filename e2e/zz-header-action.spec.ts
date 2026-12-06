import { expect, test } from './fixtures';

test('the header action publishes all drafts after confirming', async ({ page }) => {
    await page.goto('/admin/acme/posts');
    await page.getByRole('button', { name: 'Publish all drafts' }).click();
    const dialog = page.getByRole('alertdialog').or(page.getByRole('dialog'));
    await expect(dialog).toContainText('Every draft goes live right away.');
    await dialog
        .getByRole('button', { name: /confirm|publish|yes/i })
        .last()
        .click();
    await expect(page.getByText('Drafts published.')).toBeVisible();
});
