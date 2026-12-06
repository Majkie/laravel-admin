import { execFileSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
export const runDir = join(root, 'e2e', '.run');
export const port = process.env.E2E_PORT ?? '8765';

export function prepare() {
    if (!process.env.E2E_SKIP_BUILD) execFileSync('npm', ['run', 'build'], { cwd: root, stdio: 'inherit' });
    execFileSync('cargo', ['build', '--quiet'], { cwd: root, stdio: 'inherit' });
    rmSync(runDir, { recursive: true, force: true });
    mkdirSync(join(runDir, 'storage', 'app'), { recursive: true });
    mkdirSync(join(runDir, 'storage', 'logs'), { recursive: true });
    mkdirSync(join(runDir, 'public'), { recursive: true });
    for (const name of ['resources', 'database', 'bootstrap', 'lang']) {
        if (existsSync(join(root, name))) symlinkSync(join(root, name), join(runDir, name));
    }
    cpSync(join(root, 'public', 'build'), join(runDir, 'public', 'build'), { recursive: true });
    cpSync(join(root, 'public', 'favicon.ico'), join(runDir, 'public', 'favicon.ico'));
    const env = readFileSync(join(root, '.env'), 'utf8')
        .split('\n')
        .filter((line) => !/^(APP_URL|DATABASE_URL|APP_DEBUG|SESSION_SECURE_COOKIE)=/.test(line))
        .concat([
            `APP_URL=http://127.0.0.1:${port}`,
            'APP_DEBUG=false',
            'DATABASE_URL=sqlite://storage/app/e2e.sqlite?mode=rwc',
        ]);
    writeFileSync(join(runDir, '.env'), env.join('\n'));
    const bin = join(root, 'target', 'debug', 'laravel-admin-playground');
    execFileSync(bin, ['migrate:fresh', '--seed'], { cwd: runDir, stdio: 'inherit' });
}

export const binary = join(root, 'target', 'debug', 'laravel-admin-playground');
