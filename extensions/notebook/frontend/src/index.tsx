import { useEffect, useRef, useState } from 'react';
import { ArrowUpRight, Check, Copy, NotebookPen, Plus, RefreshCw, Search, Trash2, X } from 'lucide-react';
import { getT } from './i18n';
import type { PanelProps, WorkspaceExtension, WorkspaceHost } from '@airoom/sdk/workspace';
import { draftFromMessages, listNotes, noteFields, type NoteEditorTarget, type NoteSummary, type NoteText } from './notebook';

export function workspaceExtension(lang: string): WorkspaceExtension {
  const t = getT(lang);
  return {
    title: t.notebook, description: t.description, Icon: NotebookPen, fullHeight: true,
    messageActions: [{
      id: 'save', label: t.addToNote, selectionLabel: t.selectionToNote, multiLabel: t.selectForNote,
      run: (host, messages, selection) => openEditor(host, lang, draftFromMessages(messages, selection)),
    }],
  };
}

function openEditor(host: WorkspaceHost, lang: string, target: NoteEditorTarget) {
  host.openDialog(close => <NoteEditor host={host} target={target} lang={lang} onClose={close} />);
}

const iconButton = 'p-1.5 rounded-lg text-slate-400 hover:text-white hover:bg-slate-800 cursor-pointer';
const primary = 'inline-flex items-center gap-1 rounded-lg bg-blue-600 hover:bg-blue-500 px-3 py-2 text-white cursor-pointer disabled:opacity-50 disabled:cursor-default';
const field = 'rounded-lg border border-slate-700 focus:border-blue-400 outline-none px-3 py-2';

export function Panel({ lang, host, refresh }: PanelProps) {
  if (!host) return <p className="p-3 text-xs">{getT(lang).unavailable}</p>;
  return <Notebook lang={lang} host={host} refresh={refresh} />;
}

function Notebook({ host, lang, refresh }: { host: WorkspaceHost; lang: string; refresh: number }) {
  const { records, openMessage: onSource } = host;
  const onOpen = (target: NoteEditorTarget) => openEditor(host, lang, target);
  const t = getT(lang);
  const [query, setQuery] = useState('');
  const [notes, setNotes] = useState<NoteSummary[] | null>(null);
  const [error, setError] = useState('');
  const [reload, setReload] = useState(0);
  const [confirmDelete, setConfirmDelete] = useState<NoteSummary | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [deleteError, setDeleteError] = useState<{ id: string; message: string } | null>(null);

  useEffect(() => {
    let active = true;
    setConfirmDelete(null);
    setDeleteError(null);
    setError('');
    setNotes(null);
    const timer = window.setTimeout(async () => {
      try {
        const result = await listNotes(records, query, () => active);
        if (active) setNotes(result);
      } catch (err) {
        if (active) setError(String(err));
      }
    }, query ? 180 : 0);
    return () => { active = false; window.clearTimeout(timer); };
  }, [records, query, reload, refresh]);

  async function deleteNote(note: NoteSummary) {
    if (deleting || note !== confirmDelete) return;
    setDeleting(true);
    try {
      const result = await records({ action: 'delete', id: note.id, revision: note.revision });
      if (result.kind === 'saved') {
        setNotes(current => current?.filter(item => item.id !== note.id) ?? null);
      } else {
        setDeleteError({ id: note.id, message: t.noteDeleteConflict });
      }
    } catch (err) {
      setDeleteError({ id: note.id, message: String(err) });
    } finally {
      setDeleting(false);
      setConfirmDelete(null);
    }
  }

  const time = new Intl.DateTimeFormat(lang, { dateStyle: 'short', timeStyle: 'short' });
  return (
    <section className="flex flex-col min-h-0 flex-1 text-xs text-slate-200">
      <header className="p-3 border-b border-slate-800 space-y-3">
        <div className="flex items-center gap-1">
          <NotebookPen size={16} className="text-amber-300" />
          <h2 className="font-semibold text-sm mr-auto">{t.notebook}</h2>
          <button className={iconButton} title={t.noteRefresh} aria-label={t.noteRefresh} disabled={deleting} onClick={() => setReload(n => n + 1)}>
            <RefreshCw size={14} />
          </button>
          <button className={primary} onClick={() => onOpen({ title: '', body: '' })}>
            <Plus size={14} />{t.newNote}
          </button>
        </div>
        <label className="flex items-center relative">
          <Search className="absolute left-2 text-slate-400" size={14} />
          <input type="search" className={field + ' w-full pl-7'} aria-label={t.noteSearch}
            placeholder={t.noteSearch} value={query} disabled={deleting} onChange={e => setQuery(e.target.value)} />
        </label>
      </header>
      <div className="min-h-0 overflow-y-auto p-3 space-y-2">
        {error ? <p role="alert" className="break-words text-rose-300">{error}</p>
          : !notes?.length && <p className="py-10 px-3 text-slate-400 text-center leading-6">
            {notes === null ? t.noteLoading : query.trim() ? t.noNoteResults : t.noNotes}
          </p>}
        {notes?.map(note => {
          const { room_id, message_id } = note;
          return (
            <article key={note.id} className="relative rounded-xl border border-slate-800 bg-slate-900/70 hover:border-slate-600">
              <button onClick={() => onOpen({ id: note.id })} disabled={confirmDelete === note}
                className="block w-full text-left p-3 cursor-pointer disabled:cursor-default">
                <span className="block pr-7 font-medium text-sm text-slate-100 truncate">{note.title}</span>
                <span className="block mt-1 text-[11px] text-slate-500">{time.format(note.updated_at)}</span>
                <span className="line-clamp-3 mt-2 whitespace-pre-wrap break-words leading-5 text-slate-300">{note.preview}</span>
              </button>
              {confirmDelete === note ? (
                <div className="flex flex-wrap items-center justify-end gap-2 px-3 pb-3">
                  <span role="alert" className="w-full text-rose-300">{t.noteDelete}</span>
                  <button autoFocus disabled={deleting} className={iconButton} onClick={() => setConfirmDelete(null)}>{t.cancel}</button>
                  <button disabled={deleting} className="rounded-lg px-3 py-2 bg-rose-700 hover:bg-rose-600 cursor-pointer disabled:opacity-50"
                    onClick={() => void deleteNote(note)}>{t.delete}</button>
                </div>
              ) : note.revision != null && (
                <button className={iconButton + ' absolute top-2 right-2 hover:text-rose-300'} disabled={deleting}
                  title={t.delete} aria-label={`${t.delete} ${note.title}`}
                  onClick={() => { setDeleteError(null); setConfirmDelete(note); }}>
                  <Trash2 size={15} />
                </button>
              )}
              {deleteError?.id === note.id && (
                <p role="alert" className="px-3 pb-3 break-words text-rose-300">{deleteError.message}</p>
              )}
              {room_id && message_id && (
                <button title={t.noteSource} onClick={() => onSource(room_id, message_id)}
                  className="flex items-center gap-1 text-blue-300 hover:text-blue-200 w-full px-3 py-2 border-t border-slate-800 cursor-pointer">
                  <ArrowUpRight size={14} className="shrink-0" />
                  <span className="truncate">{note.room_name} · {note.sender}</span>
                </button>
              )}
            </article>
          );
        })}
      </div>
    </section>
  );
}

function NoteEditor({ host, target, lang, onClose }: {
  host: WorkspaceHost; target: NoteEditorTarget; lang: string; onClose: () => void;
}) {
  const { records, copyText } = host;
  const t = getT(lang);
  const dialog = useRef<HTMLDialogElement>(null);
  const id = 'id' in target ? target.id : null;
  const [initial, setInitial] = useState<NoteText & { revision?: number } | null>('id' in target ? null : target);
  const [title, setTitle] = useState(initial?.title ?? '');
  const [body, setBody] = useState(initial?.body ?? '');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [copied, setCopied] = useState(false);
  const [confirm, setConfirm] = useState<'delete' | 'discard' | null>(null);
  const dirty = initial && (title !== initial.title || body !== initial.body);
  const canSave = !!initial && !!title.trim() && !!body.trim() && !busy;

  useEffect(() => {
    const el = dialog.current!;
    el.showModal();
    el.querySelector('input')?.select();
    return () => el.close();
  }, []);
  useEffect(() => {
    if (!id) return;
    let active = true;
    records({ action: 'read', id }).then(result => {
      if (!active) return;
      if (result.kind !== 'detail') return setError(t.noteConflict);
      const { title, body } = result.fields;
      setInitial({ title, body, revision: result.revision });
      setTitle(title);
      setBody(body);
    }).catch(err => { if (active) setError(String(err)); });
    return () => { active = false; };
  }, [records, id, t]);
  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), 1800);
    return () => window.clearTimeout(timer);
  }, [copied]);

  function cancel() {
    if (busy) return;
    if (confirm) setConfirm(null);
    else if (dirty) setConfirm('discard');
    else onClose();
  }

  async function submit(remove = false) {
    if (!initial || busy || (!remove && !canSave)) return;
    setBusy(true);
    setError('');
    setConfirm(null);
    try {
      const fields = noteFields({ title, body });
      if (!remove && !fields) return setError(t.invalidNote);
      const result = await records('id' in target
        ? remove
          ? { action: 'delete', id: target.id, revision: initial.revision! }
          : { action: 'update', id: target.id, revision: initial.revision!, fields: fields! }
        : { action: 'create', message_id: target.message_id, fields: fields! });
      if (result.kind === 'saved') {
        onClose();
        host.refreshPanel(!id);
      } else setError(t.noteConflict);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  const label = id ? t.editNote : t.newNote;
  return (
    <dialog ref={dialog} aria-label={label} onCancel={e => { e.preventDefault(); cancel(); }}
      onKeyDown={e => {
        e.stopPropagation();
        if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
          e.preventDefault();
          if (!confirm) void submit();
        }
      }}
      className="m-auto w-[calc(100%-2rem)] max-w-2xl rounded-2xl border border-slate-700 bg-slate-950 shadow-2xl backdrop:bg-black/60">
      <div className="flex flex-col p-4 gap-3 text-slate-200 text-sm max-h-[85vh] overflow-auto">
        <header className="flex items-center gap-2">
          <NotebookPen className="text-amber-300" size={17} />
          <h2 className="mr-auto font-semibold">{label}</h2>
          <button className={iconButton} title={t.close} aria-label={t.close} onClick={cancel}><X size={16} /></button>
        </header>
        {!initial && !error && <p>{t.noteLoading}</p>}
        {initial && <>
          <input autoFocus aria-label={t.noteTitle} placeholder={t.noteTitle} maxLength={160} value={title}
            className={field + ' font-medium'} disabled={busy || !!confirm} onChange={e => setTitle(e.target.value)} />
          <textarea aria-label={t.noteBody} placeholder={t.noteBody} value={body} disabled={busy || !!confirm}
            className={field + ' min-h-24 h-[45vh] resize-none leading-6'} onChange={e => setBody(e.target.value)} />
        </>}
        {error && <p role="alert" className="text-xs text-rose-300 break-words">{error}</p>}
        {initial && <footer className="flex items-center flex-wrap gap-2 text-xs">
          {confirm ? <>
            <span role="alert" className="mr-auto text-rose-300">{confirm === 'delete' ? t.noteDelete : t.noteDiscard}</span>
            <button className={iconButton} onClick={cancel}>{t.cancel}</button>
            <button className="rounded-lg px-3 py-2 bg-rose-700 hover:bg-rose-600 cursor-pointer"
              onClick={() => confirm === 'delete' ? void submit(true) : onClose()}>
              {confirm === 'delete' ? t.delete : t.noteDiscardAction}
            </button>
          </> : <>
            {id && <button disabled={busy} className={iconButton + ' hover:text-rose-300'} title={t.delete}
              aria-label={t.delete} onClick={() => setConfirm('delete')}><Trash2 size={16} /></button>}
            <button className={iconButton + ' flex items-center gap-1 mr-auto'} disabled={!body}
              onClick={async () => {
                if (await copyText(body, dialog.current!)) setCopied(true);
                else setError(t.errorCopyFailed);
              }}>
              {copied ? <Check size={14} /> : <Copy size={14} />}{copied ? t.copied : t.copy}
            </button>
            <button disabled={busy} className={iconButton} onClick={cancel}>{t.cancel}</button>
            <button disabled={!canSave} className={primary} onClick={() => void submit()}>{busy ? t.saving : t.save}</button>
          </>}
        </footer>}
      </div>
    </dialog>
  );
}
