import { useState } from 'react';
import { reviewPrompt, type Assessment, type SaveIssue } from '../designReview';
import { IssueForm } from './DesignIssues';

const labels: Record<string, string> = {
  unregistered: '未登记已选型号的 PDF',
  link_only: '仅有链接',
  missing_or_invalid: '缺少有效缓存',
  extraction_failed: '无法提取文本',
  no_hits: '未检索到相关章节',
  page_leads: '已找到相关页',
  operating: '工作条件',
  absolute: '绝对最大额定值',
  package: '封装',
  pins: '引脚',
  application: '应用电路',
  no_net_record: '无网络记录',
  single_power_pin: '电源输入仅一个端点',
  single_endpoint: '单端点',
  multiple_endpoints: '多个端点',
};

export function PartAssessment({
  a,
  zh,
  insert,
  save,
  label,
}: {
  a: Assessment;
  zh: boolean;
  insert?: (s: string) => void;
  save: SaveIssue;
  label: (s: string) => string;
}) {
  const [filter, search] = useState('');
  const t = (k: string) => (zh ? (labels[k] ?? label(k)) : label(k));
  const flagged = (row: string[]) =>
    !['matched', 'no_vendor_data'].includes(row[4]) ||
    ['single_power_pin', 'no_net_record'].includes(row[7]);
  const rows = a.rows.filter((r) => r.join(' ').toLowerCase().includes(filter.trim().toLowerCase()));
  return (
    <section className="space-y-2 rounded border border-teal-800 p-2">
      <strong className="text-teal-200">
        {a.ref} · {zh ? '手册审查' : 'Datasheet review'}
      </strong>
      <div>
        <p>
          {zh ? '原厂引脚匹配' : 'Vendor pins matched'} {a.vendorMatched}/{a.pinCount} ·{' '}
          {zh ? '引脚待排查' : 'Pin alerts'} {a.attention}
        </p>
        {a.notes && <p className="text-amber-200">{a.notes.split(', ').map(t).join(' · ')}</p>}
        {!!a.skippedLibraries && (
          <p className="text-amber-200">
            {zh ? '已跳过库' : 'Skipped libraries'} {a.skippedLibraries}
          </p>
        )}
        {!a.pinSource?.cached && (
          <p className="text-amber-200">{zh ? '未核对原厂引脚表' : 'Vendor pin table unchecked'}</p>
        )}
        <p>{t(a.pdfStatus)}</p>
        {a.pdf && (
          <details>
            <summary className="cursor-pointer">
              {a.pdf.vendor} · {a.pdf.mpn}
            </summary>
            {a.pdf.url}
            <p>{a.pdf.sha256}</p>
          </details>
        )}
        {a.pdfTable && <section className="mt-2 rounded border border-slate-700 p-2 space-y-1 break-words">
          <strong>{zh ? 'PDF 工作电压核对' : 'PDF operating voltage check'}</strong>
          <p>{a.pdfTable.source} · p.{a.pdfTable.page} · {a.pdfTable.heading}</p>
          <p className={a.pdfTable.status === 'matched' ? 'text-teal-200' : 'text-amber-200'}>
            {a.pdfTable.status === 'matched' ? (zh ? '所选行与参数库一致' : 'Selected rows match library')
              : a.pdfTable.status === 'different' ? (zh ? '与参数库不符' : 'Library mismatch')
              : (zh ? '表格提取不完整' : 'Incomplete table extraction')}
            {' · '}{a.pdfTable.rows.length}/{a.pdfTable.expected}
          </p>
          {a.pdfTable.rows.map(x => <details key={x.symbol}>
            <summary className={'cursor-pointer ' + (x.matches ? 'text-sky-200' : 'text-amber-200')}>
              {x.symbol} · {x.minV}–{x.maxV} V
              {x.typV !== null && ' · ' + (zh ? '典型值 ' : 'typ. ') + x.typV + ' V'}
              {!x.matches && (zh ? ' · 不一致' : ' · mismatch')}
            </summary>
            <p className="text-slate-300">{x.line}</p>
          </details>)}
          <p className="text-slate-400">{zh ? '仅核对所列行，未覆盖其他条件和脚注。' : 'Only the listed rows are checked. Review other conditions and footnotes.'}</p>
        </section>}
        {a.excerpts.map((x) => (
          <div key={x.topic} className="border-t border-slate-800 py-1 break-words">
            <span className="text-teal-200">
              p.{x.page} · {t(x.topic)}
            </span>{' '}
            · {x.line}
          </div>
        ))}
      </div>
      <p className="text-amber-200 break-words">
        {zh
          ? '页码仅供定位。请对照原页表格和脚注核实工作条件、绝对极限与外围电路。'
          : 'Page leads only. Verify original tables, notes, operating limits and application circuit.'}
      </p>
      <details open={!!a.attention}>
        <summary className="cursor-pointer">
          {zh ? '图纸引脚、焊盘与网络' : 'Pins, pads and nets'} · {a.rows.length}
        </summary>
        <input
          type="search"
          className="rounded border border-slate-700 bg-slate-900 text-slate-100 p-1 w-full"
          value={filter}
          onChange={(e) => search(e.target.value)}
          placeholder={zh ? '筛选引脚或网络' : 'Filter pins or nets'}
        />
        <div className="max-h-52 overflow-y-auto">
          {rows.map((r) => (
            <p
              key={r[0]}
              className={'py-1 border-b border-slate-800 ' + (flagged(r) ? 'text-rose-300' : '')}
            >
              {r[0]} {r[1]} → {r[5] || '—'} · {r[6]} · {t(r[7])} · {zh ? '焊盘' : 'Pad'} {r[2] || '—'} ·{' '}
              {r[3]} {t(r[4])}
            </p>
          ))}
        </div>
      </details>
      {insert && (
        <button className="cursor-pointer text-teal-200" onClick={() => insert(reviewPrompt(a, zh))}>
          {zh ? '插入 AI 审查请求' : 'Insert AI review request'}
        </button>
      )}
      <IssueForm
        zh={zh}
        anchor={{ ref: a.ref }}
        save={save}
        initial={a.notes ? a.notes.split(', ').map(t).join(' · ') : ''}
      />
    </section>
  );
}
