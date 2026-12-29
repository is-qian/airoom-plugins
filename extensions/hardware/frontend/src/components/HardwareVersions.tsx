import { useState } from 'react';
import { getT, type Lang } from '@airoom/sdk/i18n';
import { NativeReview, type Preview } from './NativeEditor';
import type { HardwareTarget, Part, ValueEdit } from '../hardware';

export type Version = {
  note?: string; project: string; parent: string; baseRevision: string; revision: string; created: string; edit?: ValueEdit; edits?: ValueEdit[];
};
const field = 'w-full min-w-0 p-1.5 rounded border border-slate-700 bg-slate-950';
const button = 'p-1.5 rounded bg-teal-800 text-teal-50 enabled:hover:bg-teal-700 enabled:cursor-pointer disabled:opacity-50';

export function HardwareVersions({ lang, path, revision, parts, versions, change, query, open, insert }: {
  lang: Lang; path: string; revision: string; parts: Part[]; versions: Version[];
  change?: HardwareTarget['change'];
  query:<T>(args: Record<string,unknown>)=>Promise<T>;
  open: (file: string) => void;
  insert?: (text: string) => void;
}) {
  const t = getT(lang);
  const [edit, setEdit] = useState(change?.edit);
  const zh = lang === 'zh-CN';
  const [batch, queue] = useState<ValueEdit[]>(change?.edits ?? []);
  const [note,setNote]=useState('');
  const [preview, show] = useState<Preview>();
  const all = edit ? [...batch,edit] : batch;
  const invalid = all.length > 32 || new Set(all.map(e=>e.reference)).size !== all.length ||
    all.some(e=>!e.after.trim() || e.before===e.after);
  const [busy, setBusy] = useState(false);
  const [error, fail] = useState('');
  const current = versions.find(v => v.project === path);
  const related = new Set([path]);
  for (let i = 0; i < versions.length; i++) {
    const previous = related.size;
    for (const v of versions) {
      if (related.has(v.project) || related.has(v.parent)) {
        related.add(v.project);
        related.add(v.parent);
      }
    }
    if (previous === related.size) break;
  }
  const family = versions.filter(v => related.has(v.project));
  const roots = [...related].filter(p => !family.some(v => v.project === p));
  const stale = !!change && change.revision !== revision;
  async function submit(approve?: boolean) {
    setBusy(true); fail('');
    try {
      if(preview?.proposal && preview.project){
        await query({action:approve?'publish':'discard',proposal:preview.proposal});
        if(approve)open(preview.project);
        show(undefined);
      }else{
        const result=await query<Preview>({action:'revise',path,revision,note,edits:all.length?all:undefined});
        if(all.length && result.proposal)show(result);
        else if(!all.length && result.project)open(result.project);
        else throw Error(zh?'未能生成提案':'Proposal unavailable');
      }
    }
    catch (err) { show(undefined);fail(String(err)); }
    finally { setBusy(false); }
  }
  return <div className="space-y-2.5">
    <div className="rounded-lg border border-slate-700 p-2.5 space-y-2">
      <strong className="text-teal-200 break-all">{path}</strong>
      <p className="text-slate-400">{t.hwVersionHint}</p>
      {current && current.revision !== revision && <p className="text-amber-300">{t.hwExternalEdit}</p>}
      {stale ? <p role="alert" className="text-amber-300">{t.hwOutdated}</p> : preview ? <fieldset className="min-w-0 space-y-2" disabled={busy}>
        <NativeReview lang={lang} preview={preview} save={()=>void submit(true)} reset={()=>void submit(false)} onInsert={insert}/>
      </fieldset> : <>
        <select aria-label={t.hwEditValue} className={field} disabled={busy}
          value={edit ? parts.findIndex(p => p.ref === edit.reference && p.value === edit.before) : ''}
          onChange={e => {
            const p = parts[Number(e.target.value)];
            setEdit(e.target.value ? { reference: p.ref, before: p.value, after: '' } : undefined);
             fail('');
          }}>
          <option value="">{t.hwCopyVersion}</option>
          {parts.map((p,i) => <option key={i} value={i}>{p.ref} · {p.value}</option>)}
          {edit && <option value="-1" disabled>{edit.reference} · {edit.before}</option>}
        </select>
        {edit && <>
          <input className={field} maxLength={128} value={edit.after} aria-label={t.hwEditValue}
            placeholder={t.hwEditValue} disabled={busy} onChange={e => {  setEdit({ ...edit, after: e.target.value }); }} />
          <p className="font-mono break-all text-teal-200">{edit.reference} · {edit.before} → {edit.after || '…'}</p>
        </>}
        {edit && <button type="button" className={button} disabled={busy || invalid} onClick={() => {
          queue(all); setEdit(undefined);
        }}>{zh ? '加入批量修改' : 'Add to batch'}</button>}
        {batch.map(e => <div key={e.reference} className="flex justify-between gap-2 break-all font-mono">
          {e.reference} · {e.before} → {e.after}
          <button type="button" disabled={busy} onClick={() => {queue(batch.filter(b=>b!==e));}}>{zh?'移除':'Remove'}</button>
        </div>)}
        {!!all.length && <p className="text-amber-200">{zh?'仅修改数值，原料号保留。请复核选型和额定值。':'Values only. Review the unchanged MPN and ratings.'}</p>}
        {invalid && all.length>1 && <p className="text-amber-200">{zh?'请核对新值、重复位号和 32 项上限。':'Check values, duplicate references and 32 item limit.'}</p>}
        <label className="block space-y-1 text-slate-400">
          <span>{zh?'版本说明（可选，保存在工程，员工可查）':'Version note (optional, stored in project, visible to agents)'}</span>
          <input className={field} value={note} disabled={busy} maxLength={240} onChange={e=>setNote(e.target.value)}/>
        </label>
        <div className="flex flex-wrap gap-1.5">
          <button type="button" className={button} disabled={busy || invalid}
            onClick={()=>submit()}>{busy ? t.hwWait : all.length ? (zh?'原生预览改值':'Preview native edits') : t.hwSaveVersion}</button>
          {insert && <button type="button" className="p-1.5 rounded border border-slate-700 cursor-pointer"
            onClick={() => insert(t.hwAskRevision + '\n' + JSON.stringify({ path, revision, edits:all }))}>{t.hwRequest}</button>}
        </div>
      </>}
      {error && <p className="text-amber-300 break-words" role="alert">{error}</p>}
    </div>
    {!!family.length && <div className="space-y-1">
      <strong>{t.hwHistory}</strong>
      {family.map(v => <button key={v.project} type="button" disabled={v.project === path || busy}
        className="block w-full text-left rounded p-2 bg-slate-900 enabled:hover:bg-slate-800 enabled:cursor-pointer disabled:text-teal-300"
        onClick={() => open(v.project)}>
        <div>{new Date(v.created).toLocaleString(lang)} · {v.revision.slice(0,10)}</div>
        {v.note && <div className="break-all">{v.note}</div>}
        <div className="break-all">{v.edits?.length ? v.edits.map(e=>e.reference+" "+e.before+" → "+e.after).join(" · ") : v.edit ? v.edit.reference + ' · ' + v.edit.before + ' → ' + v.edit.after : t.hwCopyVersion}</div>
        <div className="text-[11px] text-slate-400 break-all">↳ {v.parent} · {v.baseRevision.slice(0,10)}</div>
      </button>)}
      {roots.map(file => <button key={file} type="button" className="text-left break-all p-2 text-teal-200 enabled:cursor-pointer"
        disabled={file === path || busy} onClick={() => open(file)}>{t.hwOriginal} · {file}</button>)}
    </div>}
  </div>;
}
