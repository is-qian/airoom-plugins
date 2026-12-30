export interface NoteSummary {
  id: string;
  revision: number;
  title: string;
  preview: string;
  updated_at: number;
  message_id: string | null;
  room_id: string | null;
  room_name: string | null;
  sender: string | null;
}

export interface NoteText {
  title: string;
  body: string;
}

export type NoteDraft = NoteText & { message_id?: string };
export type NoteEditorTarget = NoteDraft | { id: string };

export type NoteRequest =
  | { action: 'list'; query: string }
  | { action: 'read'; id: string }
  | ({ action: 'create' } & NoteDraft)
  | ({ action: 'update'; id: string; revision: number } & NoteText)
  | { action: 'delete'; id: string; revision: number };

export type NoteResponse =
  | { kind: 'list'; notes: NoteSummary[] }
  | ({ kind: 'detail'; revision: number } & NoteText)
  | { kind: 'saved' | 'conflict' };

export type NoteQuery = (request: NoteRequest) => Promise<NoteResponse>;
export interface NotebookProps {
  request: NoteQuery;
  onOpen: (target: NoteEditorTarget) => void;
  onSource: (roomId: string, messageId: string) => void;
  refresh: number;
}

export interface NoteEditorProps {
  lang: string;
  target: NoteEditorTarget;
  request: NoteQuery;
  copyText: (text: string, container: HTMLElement) => Promise<boolean>;
  onClose: () => void;
  onSaved: () => void;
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
