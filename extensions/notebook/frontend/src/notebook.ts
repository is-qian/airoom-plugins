import type { WorkspaceHost, RecordSummary } from '@airoom/sdk/workspace';

export type NoteSummary = Omit<RecordSummary, 'fields'> & { title: string; preview: string };

export interface NoteText {
  title: string;
  body: string;
}

export type NoteDraft = NoteText & { message_id?: string };
export type NoteEditorTarget = NoteDraft | { id: string };

export function noteFields({ title, body }: NoteText) {
  const name = title.trim();
  if (!name || Array.from(name).length > 160 || !body.trim()) return null;
  return { title: name, body };
}

export async function listNotes(records: WorkspaceHost['records'], query: string, active: () => boolean) {
  const notes: NoteSummary[] = [];
  while (active()) {
    const result = await records({ action: 'list', query, offset: notes.length });
    if (result.kind !== 'list') throw new Error('Invalid record list');
    for (const { fields, ...info } of result.records) {
      notes.push({ ...info, title: fields.title, preview: Array.from(fields.body).slice(0, 150).join('') });
    }
    if (!result.more || !result.records.length) break;
  }
  return notes;
}

type Excerpt = { id: string; sender_name: string; content: string };

export function draftFromMessages(messages: Excerpt[], selection = ''): NoteDraft {
  const first = messages[0];
  if (!first) return { title: '', body: '' };
  const text = selection.trim() ? selection : first.content;
  const body = messages.length === 1 ? text
    : messages.map(m => `${m.sender_name}\n${m.content}`).join('\n\n');
  const heading = text.trim().split(/\r?\n/, 1)[0].replace(/^#{1,6}\s+/, '');
  return { title: Array.from(heading).slice(0, 48).join(''), body, message_id: first.id };
}
