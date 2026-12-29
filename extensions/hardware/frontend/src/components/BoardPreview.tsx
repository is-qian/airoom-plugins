import { lazy, Suspense } from 'react';
import { getT } from '@airoom/sdk/i18n';
import type { boardModel } from '../boardModel';

const Assembly = lazy(() => import('./HardwareAssembly'));

export function BoardPreview({ lang, model }: { lang: string; model: ReturnType<typeof boardModel> }) {
  const t = getT(lang);
  return <div className="space-y-1.5">
    <p className="text-teal-200">{model.width.toFixed(2)} × {model.height.toFixed(2)} mm · {t.hwParts} {model.bodies}</p>
    <Suspense fallback={<p>{t.hwWait}</p>}><Assembly lang={lang} blocks={model.blocks} /></Suspense>
    <p className="text-slate-400 text-[11px]">{t.hwModelLimit}</p>
    {(model.approximate || model.skipped > 0) && <p className="text-amber-300">{t.hwModelPartial}</p>}
  </div>;
}
