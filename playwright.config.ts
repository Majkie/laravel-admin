import { defineConfig, devices } from '@playwright/test';

const port = process.env.E2E_PORT ?? '8765';

export default defineConfig({
    testDir: 'e2e',
    outputDir: 'e2e/test-results',
    fullyParallel: false,
    workers: 1,
    retries: 0,
    timeout: 45_000,
    expect: { timeout: 10_000 },
    reporter: [['list']],
    use: {
        baseURL: `http://127.0.0.1:${port}`,
        locale: 'en-US',
        timezoneId: 'UTC',
        trace: 'retain-on-failure',
        screenshot: 'only-on-failure',
    },
    webServer: {
        command: 'node e2e/serve.mjs',
        url: `http://127.0.0.1:${port}/admin/login`,
        reuseExistingServer: !!process.env.E2E_REUSE,
        timeout: 240_000,
        stdout: 'pipe',
        stderr: 'pipe',
    },
    projects: [
        { name: 'setup', testMatch: /auth\.setup\.ts/ },
        {
            name: 'desktop',
            testIgnore: [/auth\.setup\.ts/, /\.mobile\.spec\.ts/],
            dependencies: ['setup'],
            use: {
                ...devices['Desktop Chrome'],
                viewport: { width: 1280, height: 800 },
                storageState: 'e2e/.run-auth.json',
            },
        },
        {
            name: 'mobile',
            testMatch: /\.mobile\.spec\.ts/,
            dependencies: ['setup'],
            use: {
                ...devices['Desktop Chrome'],
                viewport: { width: 375, height: 812 },
                hasTouch: true,
                storageState: 'e2e/.run-auth.json',
            },
        },
    ],
});
