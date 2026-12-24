import { useState } from 'react';
import { filterParts, sourcesFor, type PartsReport, type PartSource } from '../componentReport';

import { PartAssessment } from './Assessment';
import type { Assessment, SaveIssue } from '../designReview';

type Props = {
  focus?: string;
  save: SaveIssue;
  report: PartsReport;
  zh: boolean;
  path: string;
  revision: string;
  query: <T>(request: Record<string, unknown>) => Promise<T>;
  locate: (ref: string) => void;
  insert?: (line: string) => void;
};
type Details = { rows: string[][]; matches?: number; vendorMatched?: number; offset?: number };
const button =
  'shrink-0 whitespace-nowrap rounded border border-slate-700 px-2 py-1 enabled:hover:bg-slate-800 enabled:cursor-pointer disabled:opacity-60';
const input = 'min-w-0 w-full rounded border border-slate-700 bg-slate-900 text-slate-100 px-2 py-1.5';
const labels: Record<string, string> = {
  assembly_conflict: '装配标记冲突',
  series_conflict: '手册系列与符号冲突',
  pin_pad_difference: '引脚与焊盘编号有差异',
  missing_mpn: '缺料号',
  no_datasheet: '缺手册链接',
  symbol_not_indexed: '符号未索引',
  footprint_not_indexed: '封装未索引',
  no_pcb: '缺 PCB 封装',
  footprint_conflict: '封装冲突',
  mpn_conflict: '料号冲突',
  missing_pad: '缺焊盘',
  missing_pin: '缺引脚',
  no_vendor_data: '无原厂引脚表',
  matched: '匹配',
  pin_conflict: '引脚冲突',
  package_conflict: '封装不匹配',
  indexed: '已索引',
  digest_matched: '摘要一致',
  model_conflict: '模型与导入记录不符',
  source_conflict: '导入记录或库文件异常',
  project: '工程库',
  standard: '标准库',
  unresolved: '无法解析',
  unassigned: '未指定',
  no_footprint: '无封装',
  missing: '缺文件',
};

function Part({ row, docs, props }: { row: string[]; docs: PartSource[]; props: Props }) {
  const { zh, path, revision, query, locate, insert } = props;
  const [ref, value, mpn, fp, sym, step, sheet, candidate, notes, counts] = row;
  const [assessment,review] = useState<Assessment>();
  const [search, setSearch] = useState('');
  const [detail, setDetail] = useState<Details>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [filter, setFilter] = useState('');
  const [local, setLocal] = useState<PartSource[]>([]);
  const label = (key: string) => (zh ? (labels[key] ?? key) : key.replace(/_/g, ' '));
  const t = (cn: string, en: string) => (zh ? cn : en);
  async function run(action: string, source?: PartSource, offset = 0) {
    setBusy(true);
    setError('');
    setDetail(undefined);
    setFilter('');
    try {
      const plan = source ? { mpn: source.mpn, kind: source.kind } : { ref };
      if(action==='component_review') {
        review(await query<Assessment>({action, path, revision, plan}));
      } else if (action === 'component_fetch') {
        const doc = await query<PartSource>({ action, plan });
        review(undefined);
        setLocal((prev) => [doc, ...prev]);
      } else {
        setDetail(
          await query<Details>({ action, plan, path, revision, offset, query: source ? search : '' }),
        );
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  const pdf = docs.find((d) => d.kind === 'pdf');
  return (
    <details open={props.focus===ref||undefined} className="rounded border border-slate-800 p-2 break-words">
      <summary className="cursor-pointer">
        <strong className="text-teal-200">
          {ref} · {value}
        </strong>{' '}
        · {mpn || <span className="text-amber-200">{t('缺料号', 'No MPN')}</span>}
        {!['indexed','digest_matched'].includes(step) && <span className="text-amber-200"> · STEP {label(step)}</span>}
        {/conflict|difference/.test(notes) && <span className="text-red-300"> · {t('需核对', 'Check')}</span>}
      </summary>
      <div className="mt-2 space-y-2 break-all">
        <p>
          {sym} ({label(row[10] || '—')}) · {fp} ({label(row[11] || '—')}) · {t('引脚/焊盘', 'Pins/pads')} {counts} · STEP {label(step)}
        </p>
        {notes && <p className="text-amber-200">{notes.split(', ').map(label).join(' · ')}</p>}
        {candidate && (
          <p className="text-amber-200">
            {t('候选，待核对', 'Unverified candidate')} · {candidate}
          </p>
        )}
        {sheet && (
          <p>
            {t('图纸链接', 'Schematic link')} · {sheet}
          </p>
        )}
        <div className="flex flex-wrap gap-1">
          <button className={button} onClick={() => locate(ref)}>
            ⌖ {ref}
          </button>
          <button className={button} disabled={busy} onClick={() => run('component_pins')}>
            {t('核对引脚', 'Compare pins')}
          </button>
          <button className={button} disabled={busy} onClick={()=>run('component_review')}>
            {t('手册审查','Datasheet review')}
          </button>
          {insert && (
            <button
              className={button}
              onClick={() =>
                insert(
                  [
                    ref,
                    value,
                    mpn || 'MPN ?',
                    fp,
                    notes,
                    candidate ? 'Unverified candidate ' + candidate : '',
                    sheet,
                  ]
                    .filter(Boolean)
                    .join(' · '),
                )
              }
            >
              {t('插入聊天', 'Insert in chat')}
            </button>
          )}
        </div>
        {assessment && <PartAssessment a={assessment} zh={zh} insert={insert} save={props.save} label={label}/>}
        {docs.map((d) => {
          const doc = local.find((l) => l.kind === d.kind) ?? d;
          return (
            <div className="rounded bg-slate-900 p-2 space-y-1" key={d.kind}>
              <strong>
                {doc.vendor} · {doc.kind === 'pinout' ? t('引脚表', 'Pinout') : doc.kind.toUpperCase()}
              </strong>
              {doc.ratings && <p>{doc.ratings}</p>}
              <details>
                <summary className="cursor-pointer text-slate-400">
                  {t('来源与摘要', 'Source and digest')}
                </summary>
                {doc.url}
                {doc.evidence && (
                  <p>
                    {t('参数依据', 'Ratings source')} · {doc.evidence}
                  </p>
                )}
                {doc.sha256 && <p>SHA-256 · {doc.sha256}</p>}
              </details>
              {!doc.sha256 ? (
                t('仅提供链接', 'Link only')
              ) : !doc.cached ? (
                <button disabled={busy} className={button} onClick={() => run('component_fetch', doc)}>
                  {t('下载并校验', 'Download and verify')}
                </button>
              ) : doc.kind === 'pdf' ? (
                <form
                  className="flex gap-1"
                  onSubmit={(e) => {
                    e.preventDefault();
                    void run('component_document', doc);
                  }}
                >
                  <input
                    className={input}
                    placeholder={t('搜索本地 PDF', 'Search local PDF')}
                    value={search}
                    onChange={(e) => {
                      setSearch(e.target.value);
                      setDetail(undefined);
                    }}
                  />
                  <button className={button} disabled={busy || !search.trim()}>
                    {t('检索', 'Search')}
                  </button>
                </form>
              ) : (
                <span className="text-teal-300">{t('已缓存，可核对引脚', 'Cached for pin comparison')}</span>
              )}
            </div>
          );
        })}
        {busy && <p role="status">{t('处理中…', 'Working…')}</p>}
        {error && (
          <p role="alert" className="text-amber-200">
            {error}
          </p>
        )}
        {detail && (
          <div className="space-y-1">
            {detail.vendorMatched !== undefined ? (
              <>
                <p>
                  {t('原厂引脚匹配', 'Vendor pins matched')} {detail.vendorMatched}/{detail.rows.length}
                </p>
                <input
                  className={input}
                  value={filter}
                  onChange={(e) => setFilter(e.target.value)}
                  placeholder={t('筛选引脚或功能', 'Filter pins or functions')}
                />
              </>
            ) : (
              <p>
                {detail.matches} {t('页命中，每页显示首个匹配行', 'pages, first matching line per page')}
              </p>
            )}
            {detail.rows
              .filter((r) => r.join(' ').toLowerCase().includes(filter.toLowerCase()))
              .map((r) => (
                <p key={r[0]} className="border-t border-slate-800 pt-1">
                  {detail.vendorMatched === undefined ? (
                    r.join(' · ')
                  ) : (
                    <>
                      <strong className={r[4] === 'matched' ? 'text-teal-200' : 'text-amber-200'}>
                        {r[0]} · {r[1]} · {r[3]} · {label(r[4])}
                      </strong>{' '}
                      {r[5]}
                    </>
                  )}
                </p>
              ))}
            {detail.offset !== undefined && (
              <div className="flex gap-1">
                {detail.offset > 0 && (
                  <button
                    className={button}
                    onClick={() => run('component_document', pdf, detail.offset! - 20)}
                  >
                    {t('上一页', 'Previous')}
                  </button>
                )}
                {detail.offset + 20 < (detail.matches ?? 0) && (
                  <button
                    className={button}
                    onClick={() => run('component_document', pdf, detail.offset! + 20)}
                  >
                    {t('下一页', 'Next')}
                  </button>
                )}
              </div>
            )}
          </div>
        )}
      </div>
    </details>
  );
}

export function ComponentLibrary(props: Props) {
  const { zh, report } = props;
  const s = report.summary;
  const [mode, setMode] = useState('all');
  const [term, setTerm] = useState(props.focus??'');
  const [limit, setLimit] = useState(40);
  const rows = filterParts(report.rows, term, mode).filter(r=>!props.focus || term!==props.focus || r[0]===term);
  const t = (cn: string, en: string) => (zh ? cn : en);
  const modes = [
    ['all', t('全部', 'All')],
    ['missing', t('缺料号', 'Missing MPN')],
    ['step', t('缺 STEP', 'STEP gaps')],
    ['conflict', t('冲突', 'Conflicts')],
  ];
  return (
    <div className="space-y-2">
      <div className="rounded bg-slate-900 p-2 space-y-1">
        <p className="text-teal-200">
          {t('在装器件', 'Fitted BOM')} {s.total} · {t('不同料号', 'Unique MPNs')} {s.uniqueMpn} · STEP{' '}
          {s.total - s.unindexedStep.length}/{s.total}
        </p>
        <p>
          {t('缺料号', 'Missing MPN')} {s.missingMpn} · {t('图纸缺手册链接', 'Missing schematic links')}{' '}
          {s.noDatasheet}
        </p>
        <p>
          {t('仅 PCB', 'PCB only')} {s.boardOnly.length} · {t('已排除', 'Excluded')} {s.excluded.length}{' '}
          {s.excluded.join(', ')}
        </p>
        {(s.flagConflicts.length + s.extraPcb.length > 0 || !!report.skippedLibraries) && (
          <p className="text-amber-200">
            {t('装配标记或额外封装需复核', 'Check assembly flags or extra footprints')}{' '}
            {[...s.flagConflicts, ...s.extraPcb].join(', ')} · {t('跳过库', 'Skipped libraries')}{' '}
            {report.skippedLibraries}
          </p>
        )}
        <details>
          <summary className="cursor-pointer">
            {t('缺料号分组', 'Missing MPN groups')} · {s.missingGroups}
          </summary>
          {report.groups.map((g, i) => (
            <p className="break-all mt-1" key={i}>
              {g.value} · {g.footprint} · {g.refs.join(', ')}
            </p>
          ))}
        </details>
      </div>
      <p className="text-slate-400">
        {t(
          '候选按符号、标称值和封装匹配，需核对功率、耐压及降额。标准 STEP 核对索引，立创 STEP 核对导入摘要，尺寸与方向待验证。展开位号可查原厂资料。',
          'Candidates match symbol, value and footprint only. Verify ratings and derating. Standard STEP checks names, LCSC checks digests. Verify geometry separately. Expand a part for sources.',
        )}
      </p>
      <div className="flex flex-wrap gap-1">
        {modes.map(([id, name]) => (
          <button
            key={id}
            className={button + (mode === id ? ' bg-teal-900' : '')}
            aria-pressed={id === mode}
            onClick={() => {
              setMode(id);
              setLimit(40);
            }}
          >
            {name}
          </button>
        ))}
      </div>
      <input
        type="search"
        className={input}
        placeholder={t('筛选位号、料号或封装', 'Filter by reference, MPN or footprint')}
        value={term}
        onChange={(e) => {
          setTerm(e.target.value);
          setLimit(40);
        }}
      />
      <p>
        {rows.length} {t('条记录', 'results')}
      </p>
      {rows.slice(0, limit).map((row) => (
        <Part key={row[0]} row={row} props={props} docs={sourcesFor(row, report.documents)} />
      ))}
      {limit < rows.length && (
        <button className={button} onClick={() => setLimit(limit + 40)}>
          +40
        </button>
      )}
    </div>
  );
}
