import { useState } from 'react';
import type { Lang } from '@airoom/sdk/i18n';
import { Plot } from './HardwarePlot';
import { bomChanges, customExample } from '../partEdits';

type Props = {
  lang: Lang;
  path: string;
  revision?: string;
  query: <T>(request: Record<string, unknown>) => Promise<T>;
  onSaved: (path: string) => void;
};
type Check = { total: number; errors: number; warnings: number; skippedLibraries: number; rows: string[][] };
type Preview = {
  proposal?: string;
  project?: string;
  folder?: string;
  mode?: string;
  library?: string;
  symbols?: string[];
  footprints?: string[];
  symbol?: string;
  footprint?: string;
  mpn?: string;
  manufacturer?: string;
  step?: boolean;
  pins?: Record<string, string>;
  pads?: number;
  sourceSha256?: string;
  stepSha256?: string;
  symbolSha256?: string;
  footprintSha256?: string;
  messages?: string[];
  files?: string[];
  pages?: number;
  board?: boolean;
  erc?: Check;
  drc?: Check;
  bom?: Record<'removed' | 'added', { rows: string[][] }>;
};
const button =
  'rounded border border-slate-700 px-2 py-1.5 enabled:cursor-pointer enabled:hover:bg-slate-800 disabled:opacity-50';
const input = 'rounded border border-slate-700 bg-slate-900 px-2 py-1.5 w-full min-w-0';
const panel = 'space-y-2 border border-slate-700 rounded-md p-2 break-words';
const primary =
  'px-3 py-1.5 bg-teal-700 text-white rounded enabled:cursor-pointer enabled:hover:bg-teal-600 disabled:opacity-50';

function usePreview({ lang, query, onSaved }: Props) {
  const t = (cn: string, en: string) => (lang === 'zh-CN' ? cn : en);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState('');
  const [result, show] = useState<Preview>();
  async function run(prepare?: () => Promise<Record<string, unknown>>, approve = false) {
    setBusy(true);
    setMessage('');
    try {
      if (prepare) {
        const next = await query<Preview>(await prepare());
        if (!next.proposal) throw Error(t('检查未通过，无法另存。', 'Checks blocked this proposal.'));
        show(next);
      } else if (result) {
        const done = await query<{ published: boolean; folder: string }>({
          action: approve ? 'publish' : 'discard',
          proposal: result.proposal,
        });
        show(undefined);
        if (done.published) {
          if (result.project) onSaved(result.project);
          else setMessage(t('已另存至 ', 'Saved to ') + done.folder);
        }
      }
    } catch (e) {
      setMessage(String(e));
      if (!prepare) show(undefined);
    } finally {
      setBusy(false);
    }
  }
  const view = (
    <>
      {busy && <p role="status">{t('处理中…', 'Working…')}</p>}
      {message && (
        <p role="status" className="text-amber-200 break-all">
          {message}
        </p>
      )}
      {result && (
        <div className="space-y-2 break-all">
          <strong className="text-teal-200">{result.project || result.folder}</strong>
          {result.library && (
            <p>
              {result.mode} · {result.library}
            </p>
          )}
          {result.symbol && (
            <>
              <p>
                {result.symbol} · {result.footprint}
              </p>
              <p>
                {result.manufacturer} {result.mpn} · {t('引脚 / 焊盘', 'Pins / pads')}{' '}
                {Object.keys(result.pins || {}).length} / {result.pads}
              </p>
              <p className="text-amber-200">
                {result.step
                  ? t('STEP 已下载，尺寸和方向待核对。', 'STEP downloaded. Check dimensions and orientation.')
                  : t('未包含 STEP。', 'No STEP included.')}{' '}
                {t('请复核引脚功能和封装尺寸。', 'Verify pin functions and footprint dimensions.')}
              </p>
              <details>
                <summary className="cursor-pointer">{t('引脚与文件摘要', 'Pins and file digests')}</summary>
                {Object.entries(result.pins || {})
                  .map(([n, p]) => n + ' · ' + p)
                  .join(' / ')}
                {(['sourceSha256', 'symbolSha256', 'footprintSha256', 'stepSha256'] as const).map(
                  (k) =>
                    result[k] && (
                      <p key={k}>
                        {k} · {result[k]}
                      </p>
                    ),
                )}
              </details>
              {result.symbols?.map((svg, i) => (
                <Plot fitHeight key={'s' + i} {...{ lang, svg }} title={result.symbol!} board={false} />
              ))}
              {result.footprints?.map((svg, i) => (
                <Plot fitHeight key={'f' + i} {...{ lang, svg }} title={result.footprint!} board />
              ))}
            </>
          )}
          {result.files && (
            <>
              <p>
                {t('图页', 'Sheets')} {result.pages} · PCB {result.board ? '✓' : '—'}
              </p>
              <details open>
                <summary className="cursor-pointer">
                  {t('转换信息和文件', 'Import messages and files')}
                </summary>
                {[...(result.messages || []), ...result.files].map((s, i) => (
                  <p key={i}>{s}</p>
                ))}
              </details>
            </>
          )}
          {result.bom &&
            (['removed', 'added'] as const).map((side) => (
              <div key={side}>
                <strong>{side === 'removed' ? t('修改前', 'Before') : t('修改后', 'After')}</strong>
                {result.bom![side].rows.map((r, i) => (
                  <p key={i}>{r.map((v) => v || '—').join(' · ')}</p>
                ))}
              </div>
            ))}
          {(['erc', 'drc'] as const).map((key) => {
            const report = result[key];
            if (!report) return null;
            return (
              <details
                key={key}
                className={report.total || report.skippedLibraries ? 'text-amber-200' : 'text-teal-200'}
              >
                <summary className="cursor-pointer">
                  {key.toUpperCase()} · {report.errors} {t('错误', 'errors')} · {report.warnings}{' '}
                  {t('警告', 'warnings')} · {report.skippedLibraries} {t('跳过的库', 'skipped libraries')}
                </summary>
                {report.rows.map((row, i) => (
                  <p key={i}>{row.join(' · ')}</p>
                ))}
                {report.total > report.rows.length && <p>{t('仅显示部分结果', 'Partial results')}</p>}
              </details>
            );
          })}
          <p className="text-slate-400">
            {t('仅保存为新副本，原文件不变。', 'Save a separate copy. Originals stay unchanged.')}
          </p>
          <div className="flex gap-2">
            <button className={primary} disabled={busy} onClick={() => run(undefined, true)}>
              {t('批准另存', 'Approve and save copy')}
            </button>
            <button className={button} disabled={busy} onClick={() => run()}>
              {t('放弃预览', 'Discard preview')}
            </button>
          </div>
        </div>
      )}
    </>
  );
  return { t, run, locked: busy || !!result, view };
}

async function encodeFile(f: File) {
  const data = await new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result).split(',')[1]);
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(f);
  });
  return { ext: f.name.split('.').pop()?.toLowerCase(), data };
}

export function PartTools(props: Props) {
  const { path, revision } = props;
  const { t, run, locked, view } = usePreview(props);
  const [mode, setMode] = useState('lcsc');
  const [name, setName] = useState('Imported');
  const [lib, setLib] = useState('MyParts');
  const [code, setCode] = useState('');
  const [record, setRecord] = useState<File>();
  const [step, setStep] = useState(true);
  const [files, selectFiles] = useState<File[]>([]);
  const [custom, edit] = useState(() => customExample('MyParts'));
  const [attach, toggle] = useState(!!revision);
  const manage = mode === 'register' || mode === 'unregister';
  async function prepare() {
    if (mode === 'project') {
      if (!files.length || files.length > 2 || files.reduce((a, b) => a + b.size, 0) > 8388608)
        throw Error(t('选择一至两个文件，总计不超过 8 MiB', 'Select 1–2 files totaling up to 8 MiB'));
      return { action: 'project_import', plan: { name, files: await Promise.all(files.map(encodeFile)) } };
    }
    if (record && mode === 'lcsc' && record.size > 2097152)
      throw Error(t('记录超过 2 MiB', 'Record exceeds 2 MiB'));
    const plan =
      mode === 'lcsc'
        ? { lcsc: code, step: step && !record, record: record ? await record.text() : undefined }
        : { mode, library: lib, ...(mode === 'custom' ? custom : {}) };
    return { action: 'component_import', plan, ...(manage || attach ? { path, revision } : {}) };
  }
  return (
    <details className={panel}>
      <summary className="cursor-pointer font-semibold">
        {t('器件库管理与嘉立创 EDA 导入', 'Project libraries and EasyEDA import')}
      </summary>
      <fieldset disabled={locked} className="space-y-2 min-w-0 border-0 p-0">
        <select
          className={input}
          value={mode}
          onChange={(e) => {
            setMode(e.target.value);
            setRecord(undefined);
            selectFiles([]);
          }}
        >
          <option value="lcsc">{t('立创编号 / 本地器件记录', 'LCSC number / local record')}</option>
          <option value="custom">{t('自定义 KiCad 符号与封装', 'Custom KiCad symbol and footprint')}</option>
          <option value="project">{t('导入嘉立创 EDA 工程', 'Import EasyEDA project')}</option>
          {revision && (
            <option value="register">{t('注册现有工程库', 'Register existing project library')}</option>
          )}
          {revision && (
            <option value="unregister">{t('取消注册并保留文件', 'Unregister and keep files')}</option>
          )}
        </select>
        {mode === 'project' ? (
          <>
            <input
              className={input}
              value={name}
              placeholder={t('新工程名', 'New project name')}
              onChange={(e) => setName(e.target.value)}
            />
            <p>
              {t(
                '选择工程包，或同时选择原理图和 PCB。合计最多 8 MiB。',
                'Select an archive or both schematic and board. 8 MiB total.',
              )}
            </p>
            <input
              type="file"
              className={input}
              multiple
              accept=".json,.zip,.epro,.epro2,.eprj,.eprj2,.esch,.epcb"
              onChange={(e) => selectFiles(Array.from(e.target.files || []))}
            />
          </>
        ) : (
          <>
            {mode === 'lcsc' ? (
              <>
                <input
                  className={input}
                  placeholder="C25804"
                  value={code}
                  onChange={(e) => setCode(e.target.value)}
                />
                <label className="block">
                  {t('本地 EasyEDA 器件记录（可选）', 'Local EasyEDA part record (optional)')}
                  <input
                    className={input}
                    type="file"
                    accept=".json"
                    onChange={(e) => setRecord(e.target.files?.[0])}
                  />
                </label>
                {!record && (
                  <label className="block">
                    <input type="checkbox" checked={step} onChange={(e) => setStep(e.target.checked)} />{' '}
                    {t('尝试获取 STEP', 'Request STEP when available')}
                  </label>
                )}
                <p className="text-slate-400">
                  {record
                    ? t(
                        '离线转换需要已缓存的转换器，不下载模型。',
                        'Offline conversion needs the cached converter. No model download.',
                      )
                    : t(
                        '将向 EasyEDA 查询编号，首次从 PyPI 获取并校验转换器。',
                        'Queries EasyEDA by number. Downloads and verifies the converter from PyPI on first use.',
                      )}
                </p>
              </>
            ) : (
              <>
                <label>
                  {t('工程库名', 'Project library')}
                  <input className={input} value={lib} onChange={(e) => setLib(e.target.value)} />
                </label>
                {mode === 'custom' ? (
                  <>
                    <p>
                      {t(
                        '粘贴单个符号和封装定义。符号的 Footprint 字段应为',
                        'Paste one symbol and footprint definition. Set the symbol Footprint field to',
                      )}{' '}
                      {lib}:…
                    </p>
                    <button className={button} onClick={() => edit(customExample(lib))}>
                      {t('填入单焊盘示例', 'Use single-pad example')}
                    </button>
                    {(['symbol', 'footprint'] as const).map((k) => (
                      <label className="block" key={k}>
                        {k === 'symbol' ? '.kicad_sym' : '.kicad_mod'}
                        <textarea
                          className={input + ' font-mono text-xs'}
                          rows={5}
                          value={custom[k]}
                          onChange={(e) => edit({ ...custom, [k]: e.target.value })}
                        />
                      </label>
                    ))}
                  </>
                ) : (
                  <p>
                    {lib}.kicad_sym · {lib}.pretty
                  </p>
                )}
              </>
            )}
            {revision && !manage && (
              <label className="block">
                <input type="checkbox" checked={attach} onChange={(e) => toggle(e.target.checked)} />{' '}
                {t('加入当前工程副本', 'Add to a project copy')}
              </label>
            )}
            {!manage && !attach && <p>{t('另存独立库', 'Save standalone library')}</p>}
          </>
        )}
        <button
          className={primary}
          disabled={mode === 'lcsc' ? !code.trim() : mode === 'project' ? !files.length : !lib.trim()}
          onClick={() => run(prepare)}
        >
          {t('检查并预览', 'Check and preview')}
        </button>
      </fieldset>
      {view}
    </details>
  );
}

export function BomEditor(props: Props & { rows: string[][] }) {
  const { path, revision, rows } = props;
  const { t, run, locked, view } = usePreview(props);
  const [refs, select] = useState<string[]>([]);
  const [query, search] = useState('');
  const [fields, set] = useState<Record<string, string>>({});
  const filtered = rows.filter((r) => r.join(' ').toLowerCase().includes(query.trim().toLowerCase()));
  const changes = bomChanges(refs, fields);
  return (
    <details className={panel}>
      <summary className="cursor-pointer font-semibold">{t('批量编辑 BOM', 'Edit BOM in bulk')}</summary>
      <fieldset className="space-y-2 min-w-0 border-0 p-0" disabled={locked}>
        <input
          className={input}
          value={query}
          placeholder={t('查找位号或料号', 'Find reference or MPN')}
          onChange={(e) => search(e.target.value)}
        />
        <div className="overflow-auto max-h-48">
          {filtered.map((r, i) => (
            <label key={i} className="block cursor-pointer break-all py-1">
              <input
                type="checkbox"
                checked={refs.includes(r[0])}
                disabled={!refs.includes(r[0]) && refs.length >= 32}
                onChange={(e) => select(e.target.checked ? [...refs, r[0]] : refs.filter((v) => v !== r[0]))}
              />{' '}
              {r.filter(Boolean).join(' · ')}
            </label>
          ))}
        </div>
        <p>
          {refs.length}/32 · {refs.join(', ')} · {t('留空保持原值', 'Leave blank to keep existing values')}
        </p>
        <div className="grid grid-cols-2 gap-2">
          {Object.entries({
            value: t('标称值', 'Value'),
            mpn: 'MPN',
            manufacturer: t('制造商', 'Manufacturer'),
            lcsc: t('立创编号', 'LCSC number'),
            footprint: t('库名:封装名', 'Library:Footprint'),
          }).map(([k, label]) => (
            <input
              key={k}
              className={input}
              value={fields[k] || ''}
              placeholder={label}
              onChange={(e) => set({ ...fields, [k]: e.target.value })}
            />
          ))}
          <select
            className={input}
            value={fields.dnp || ''}
            onChange={(e) => set({ ...fields, dnp: e.target.value })}
          >
            <option value="">{t('装配不变', 'Keep assembly')}</option>
            <option value="yes">DNP</option>
            <option value="no">{t('装配', 'Fit')}</option>
          </select>
        </div>
        <button
          className={primary}
          disabled={!refs.length || Object.keys(changes).length <= 1}
          onClick={() => run(async () => ({ action: 'bom_edit', path, revision, plan: changes }))}
        >
          {t('预览 BOM 差异', 'Preview BOM changes')}
        </button>
      </fieldset>
      {view}
    </details>
  );
}
