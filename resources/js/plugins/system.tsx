import { hooks } from '@laravel-admin/react';

hooks.register('system/EnvironmentBadge', () => (
    <span className="rounded-md border px-2 py-0.5 text-xs text-muted-foreground">system</span>
));
