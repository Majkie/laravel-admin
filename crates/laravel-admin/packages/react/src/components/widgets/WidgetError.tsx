import { useContext } from 'react';
import type { WidgetComponentProps } from '../../registries';
import Button from '../Button';
import { WidgetsPropContext } from './context';
import { reloadWidgets } from './reload';
import { t } from '@laravel-admin/core';

export default function WidgetError({ widget }: WidgetComponentProps) {
    const prop = useContext(WidgetsPropContext);
    const message = typeof widget.props.message === 'string' ? widget.props.message : t('widgets.failed');

    return (
        <div
            role="alert"
            className="flex h-full min-h-32 flex-col items-start justify-center gap-3 rounded-xl border border-admin-badge-red-fg/30 bg-admin-surface p-5 shadow-admin"
        >
            <p className="text-sm text-admin-text">{message}</p>
            <Button variant="secondary" onClick={() => reloadWidgets(prop)}>
                {t('common.try_again')}
            </Button>
        </div>
    );
}
