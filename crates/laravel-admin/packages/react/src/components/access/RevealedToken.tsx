import { CheckIcon, CopyIcon } from 'lucide-react';
import { useEffect, useState } from 'react';
import Button from '../Button';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '../ui/dialog';
import { t } from '@laravel-admin/core';

export interface IssuedToken {
    id: number;
    name: string;
    revealUrl: string;
}

const pending = new Map<string, Promise<string | null>>();

function fetchSecret(url: string) {
    let secret = pending.get(url);
    if (!secret) {
        secret = fetch(url, { headers: { Accept: 'application/json' }, credentials: 'same-origin' })
            .then((response) => (response.ok ? response.json() : null))
            .then((body: { token?: string } | null) => body?.token ?? null)
            .catch(() => null);
        pending.set(url, secret);
    }
    return secret;
}

interface RevealedTokenProps {
    token: IssuedToken | null;
    onClose: () => void;
}

export default function RevealedToken({ token, onClose }: RevealedTokenProps) {
    const [copied, setCopied] = useState(false);
    const [secret, setSecret] = useState<string | null>(null);
    const [failed, setFailed] = useState(false);
    const url = token?.revealUrl;

    useEffect(() => {
        setSecret(null);
        setFailed(false);
        if (!url) return;
        let current = true;
        void fetchSecret(url).then((value) => {
            if (!current) return;
            if (value === null) setFailed(true);
            else setSecret(value);
        });
        return () => {
            current = false;
        };
    }, [url]);

    async function copy() {
        if (!secret) return;
        await navigator.clipboard?.writeText(secret);
        setCopied(true);
        window.setTimeout(() => setCopied(false), 2000);
    }

    return (
        <Dialog open={token !== null} onOpenChange={(open) => !open && onClose()}>
            <DialogContent>
                <DialogHeader>
                    <DialogTitle>{t('tokens.reveal_title')}</DialogTitle>
                    <DialogDescription>{t('tokens.reveal_text', { name: token?.name })}</DialogDescription>
                </DialogHeader>
                <div className="flex items-center gap-2">
                    <code
                        className="min-w-0 flex-1 rounded-md border bg-muted/40 px-3 py-2 font-mono text-xs break-all select-all"
                        data-testid="issued-token"
                    >
                        {failed ? t('tokens.already_shown') : (secret ?? t('common.loading'))}
                    </code>
                    <Button
                        variant="secondary"
                        size="icon"
                        onClick={() => void copy()}
                        disabled={!secret}
                        aria-label={t('tokens.copy')}
                    >
                        {copied ? <CheckIcon aria-hidden /> : <CopyIcon aria-hidden />}
                    </Button>
                </div>
                <p className="sr-only" role="status">
                    {copied ? t('tokens.copied') : ''}
                </p>
                <DialogFooter>
                    <Button onClick={onClose}>{t('common.done')}</Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
}
