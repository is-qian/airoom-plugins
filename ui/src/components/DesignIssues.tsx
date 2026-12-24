import { useEffect, useRef, useState } from 'react';
import { describeAnchor, type Issue, type Query, type Anchor, type SaveIssue } from '../designReview';

const button =
  'rounded border border-slate-700 px-2 py-1 enabled:cursor-pointer hover:bg-slate-800 disabled:opacity-50';
const input = 'rounded border border-slate-700 bg-slate-900 p-1.5 text-slate-100';
const severityName = (level: Issue['severity'], zh: boolean) =>
  zh ? { high: '高', normal: '中', low: '低' }[level] : level;

export function useIssues(scope: string, query: Query, path: string, revision?: string) {
  const key = JSON.stringify([scope, path, revision]);
  const [state, setState] = useState<{ key: string; items: Issue[]; error?: string }>();
  const request = useRef(0);
  const [pending, wait] = useState(false);
  async function load(plan?: object) {
    const id = ++request.current;
    wait(true);
    try {
      const result = await query<{ items: Issue[] }>({ action: 'annotations', path, revision, plan });
      if (id === request.current) setState({ key, items: result.items });
    } catch (error) {
      if (id === request.current)
        setState((s) => ({ key, items: s?.key === key ? s.items : [], error: String(error) }));
      if (plan) throw error;
    } finally {
      if (id === request.current) wait(false);
    }
  }
  useEffect(() => {
    if (revision && path) void load();
    else wait(false);
    return () => {
      request.current++;
    };
  }, [key]);
  const save: SaveIssue = (anchor, text, severity) => load({ op: 'create', anchor, text, severity });
  return {
    items: state?.key === key ? state.items : [],
    error: state?.key === key ? state.error : undefined,
    pending,
    load,
    save,
  };
}

export function IssueForm({
  zh,
  anchor,
  save,
  initial = '',
  done,
}: {
  zh: boolean;
  anchor: Anchor;
  save: SaveIssue;
  initial?: string;
  done?: () => void;
}) {
  const [text, edit] = useState(initial.slice(0, 1000));
  const [severity, rate] = useState('normal');
  const [busy, wait] = useState(false);
  const [message, notify] = useState('');
  return (
    <form
      className="space-y-1"
      onSubmit={async (e) => {
        e.preventDefault();
        if (busy || !text.trim()) return;
        wait(true);
        notify('');
        try {
          await save(anchor, text.trim(), severity);
          notify(zh ? '已记录' : 'Recorded');
          edit('');
          done?.();
        } catch (err) {
          notify(String(err));
        } finally {
          wait(false);
        }
      }}
    >
      <textarea
        className={input + ' w-full'}
        rows={2}
        maxLength={1000}
        required
        disabled={busy}
        placeholder={zh ? '描述待核对的问题' : 'Describe the issue'}
        value={text}
        onChange={(e) => {
          edit(e.target.value);
          notify('');
        }}
      />
      <div className="flex gap-2 items-center">
        <select
          aria-label={zh ? '风险等级' : 'Severity'}
          value={severity}
          className={input}
          onChange={(e) => rate(e.target.value)}
        >
          {(['high', 'normal', 'low'] as const).map((s) => (
            <option key={s} value={s}>
              {severityName(s, zh)}
            </option>
          ))}
        </select>
        <button disabled={busy || !text.trim()} className={button}>
          {zh ? '记录问题' : 'Record issue'}
        </button>
        {message && (
          <span role="status" className="text-amber-200">
            {message}
          </span>
        )}
      </div>
    </form>
  );
}

export function DesignIssues({
  zh,
  issues,
  path,
  revision,
  open,
  insert,
  disabled,
}: {
  zh: boolean;
  issues: ReturnType<typeof useIssues>;
  path: string;
  revision: string;
  open: (item: Issue) => void;
  insert?: (s: string) => void;
  disabled: boolean;
}) {
  const [all, show] = useState(false);
  const [confirm, ask] = useState('');
  const { items, load, error, pending } = issues;
  const outstanding = items.filter((i) => !i.resolved);
  return (
    <details className="rounded border border-slate-700 p-2 space-y-2">
      <summary className="cursor-pointer">
        {zh ? '图纸批注与问题' : 'Design issues'} · {outstanding.length} {zh ? '待处理' : 'open'} /{' '}
        {items.length}
      </summary>
      <div className="flex gap-2 items-center">
        <label>
          <input type="checkbox" checked={all} onChange={(e) => show(e.target.checked)} />{' '}
          {zh ? '含已解决' : 'Include resolved'}
        </label>
        <button className={button} disabled={pending || disabled} onClick={() => void load()}>
          {zh ? '刷新列表' : 'Refresh list'}
        </button>
      </div>
      <p className="text-slate-400">
        {zh
          ? '仅保存在本机。可在图纸圈选后记录，或从器件审查和检查结果记录。'
          : 'Stored locally. Mark drawings or record issues from part reviews and checks.'}
      </p>
      {error && (
        <p role="alert" className="text-amber-200">
          {error}
        </p>
      )}
      {(all ? items : outstanding).map((item) => {
        const old = item.revision !== revision;
        const location = describeAnchor(item.anchor, zh);
        const update = (op: string) =>
          void load({
            op,
            id: item.id,
            version: item.version,
            ...(op === 'update' ? { resolved: !item.resolved } : {}),
          }).catch(() => {});
        return (
          <div key={item.id} className="break-words border-t border-slate-700 pt-2 space-y-1">
            <p
              className={
                item.resolved
                  ? 'text-slate-400'
                  : item.severity === 'high'
                    ? 'text-rose-300'
                    : 'text-teal-200'
              }
            >
              {severityName(item.severity, zh)} · {location} · {item.revision.slice(0, 10)}
            </p>
            {old && (
              <p className="text-amber-200">
                {zh ? '旧版问题，需重新核对位置' : 'Older revision. Check location again.'}
              </p>
            )}
            <p className="whitespace-pre-wrap">{item.text}</p>
            <p className="text-slate-400">{new Date(item.updated).toLocaleString()}</p>
            <div className="flex flex-wrap gap-1">
              <button className={button} disabled={old || disabled} onClick={() => open(item)}>
                {zh ? '查看位置' : 'Locate'}
              </button>
              <button className={button} disabled={pending || disabled} onClick={() => update('update')}>
                {item.resolved ? (zh ? '重新打开' : 'Reopen') : zh ? '标为已解决' : 'Resolve'}
              </button>
              {insert && (
                <button
                  className={button}
                  disabled={disabled}
                  onClick={() =>
                    insert([path, item.revision, location, item.severity, item.text].join(' · '))
                  }
                >
                  {zh ? '插入聊天' : 'Insert in chat'}
                </button>
              )}
              <button
                className={button}
                disabled={pending || disabled}
                onClick={() => (confirm === item.id ? update('delete') : ask(item.id))}
              >
                {confirm === item.id ? (zh ? '确认删除' : 'Confirm deletion') : zh ? '删除' : 'Delete'}
              </button>
              {confirm === item.id && (
                <button className={button} onClick={() => ask('')}>
                  {zh ? '取消' : 'Cancel'}
                </button>
              )}
            </div>
          </div>
        );
      })}
    </details>
  );
}
