import type { TableData, Widget } from '@laravel-admin/react';
import { ButtonLink, DataTable, FlashToast, Widgets } from '@laravel-admin/react';

export default function Index({ table, widgets }: { table: TableData; widgets: Widget[] }) {
    return (
        <div className="min-h-screen bg-admin-bg font-sans text-admin-text">
            <main className="mx-auto max-w-4xl px-4 py-8 sm:px-8">
                <header className="mb-6 flex flex-wrap items-center justify-between gap-3">
                    <h1 className="text-xl font-semibold tracking-tight">Posts</h1>
                    <ButtonLink href="/posts/create">New post</ButtonLink>
                </header>
                <div className="mb-6">
                    <Widgets widgets={widgets} />
                </div>
                <DataTable table={table} only="table" reloadAfterAction={['table', 'widgets']} />
            </main>
            <FlashToast />
        </div>
    );
}
