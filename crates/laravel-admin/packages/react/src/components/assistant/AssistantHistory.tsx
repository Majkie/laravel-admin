import { formatLocalDate, t } from '@laravel-admin/core';
import { History, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { cn } from '../../lib/utils';
import { Button } from '../ui/button';
import { Popover, PopoverContent, PopoverTrigger } from '../ui/popover';
import { Skeleton } from '../ui/skeleton';
import { deleteAssistantConversation, loadAssistantHistory, openAssistantConversation, useAssistant } from './store';

export default function AssistantHistory() {
    const [open, setOpen] = useState(false);
    const history = useAssistant((state) => state.history);
    const current = useAssistant((state) => state.conversationId);

    return (
        <Popover
            open={open}
            onOpenChange={(next) => {
                setOpen(next);
                if (next) void loadAssistantHistory();
            }}
        >
            <PopoverTrigger asChild>
                <Button
                    variant="ghost"
                    size="icon-sm"
                    className="size-7 text-muted-foreground"
                    aria-label={t('ai.history')}
                    title={t('ai.history')}
                >
                    <History aria-hidden />
                </Button>
            </PopoverTrigger>
            <PopoverContent align="end" className="w-72 p-1">
                <p className="px-2 py-1.5 text-xs font-medium text-muted-foreground">{t('ai.history')}</p>
                {history === null ? (
                    <div className="flex flex-col gap-2 p-2" role="status" aria-label={t('common.loading')}>
                        <Skeleton className="h-4 w-4/5" />
                        <Skeleton className="h-4 w-3/5" />
                        <Skeleton className="h-4 w-2/3" />
                    </div>
                ) : history.length === 0 ? (
                    <p className="px-2 py-4 text-center text-xs text-muted-foreground">{t('ai.history_empty')}</p>
                ) : (
                    <ul className="flex max-h-80 flex-col overflow-y-auto">
                        {history.map((conversation) => (
                            <li key={conversation.id} className="group/item relative flex items-center">
                                <button
                                    type="button"
                                    aria-current={conversation.id === current ? 'true' : undefined}
                                    onClick={() => {
                                        setOpen(false);
                                        if (conversation.id !== current)
                                            void openAssistantConversation(conversation.id);
                                    }}
                                    className={cn(
                                        'flex min-w-0 flex-1 flex-col gap-0.5 rounded-sm px-2 py-1.5 pe-8 text-start outline-none hover:bg-accent focus-visible:bg-accent',
                                        conversation.id === current && 'bg-accent/60',
                                    )}
                                >
                                    <span className="truncate text-sm">{conversation.title}</span>
                                    <time dateTime={conversation.updatedAt} className="text-xs text-muted-foreground">
                                        {formatLocalDate(conversation.updatedAt, {
                                            dateStyle: 'medium',
                                            timeStyle: 'short',
                                        })}
                                    </time>
                                </button>
                                <Button
                                    variant="ghost"
                                    size="icon-xs"
                                    className="absolute end-1 text-muted-foreground opacity-0 group-focus-within/item:opacity-100 group-hover/item:opacity-100 focus-visible:opacity-100"
                                    aria-label={t('ai.history_delete', { title: conversation.title })}
                                    title={t('common.delete')}
                                    onClick={() => void deleteAssistantConversation(conversation.id)}
                                >
                                    <Trash2 aria-hidden />
                                </Button>
                            </li>
                        ))}
                    </ul>
                )}
            </PopoverContent>
        </Popover>
    );
}
