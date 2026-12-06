import { useEffect } from 'react';

function once(selector: string, create: () => HTMLElement) {
    if (document.head.querySelector(selector)) return;
    document.head.appendChild(create());
}

export default function PanelAssets({ scripts, styles }: { scripts: string[]; styles: string[] }) {
    useEffect(() => {
        for (const href of styles) {
            once(`link[data-panel-asset="${CSS.escape(href)}"]`, () => {
                const link = document.createElement('link');
                link.rel = 'stylesheet';
                link.href = href;
                link.dataset.panelAsset = href;
                return link;
            });
        }
        for (const src of scripts) {
            once(`script[data-panel-asset="${CSS.escape(src)}"]`, () => {
                const script = document.createElement('script');
                script.type = 'module';
                script.src = src;
                script.dataset.panelAsset = src;
                return script;
            });
        }
    }, [scripts, styles]);

    return null;
}
