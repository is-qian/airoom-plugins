import type { PanelActivity } from '@airoom/sdk/workspace';
import type { Mood } from '@airoom/roomies-ui';
type ActiveWork = PanelActivity['work'];
type UnreadRooms = PanelActivity['unread'];
export type PetNotices = Record<'waiting' | 'error' | 'task' | 'dm' | 'group' | 'message', number>;

export function petActivity(work: ActiveWork) {
  let busy = false;
  let waiting = 0;
  for (const { agent_activity, pending_ids } of Object.values(work)) {
    waiting += pending_ids.length;
    if (agent_activity.some(({ status }) => status !== 'idle' && status !== 'error' &&
      (status !== 'waiting_approval' || !pending_ids.length))) busy = true;
  }
  const mood: Mood = busy ? 'busy' : waiting ? 'waiting' : 'idle';
  return { mood, waiting };
}

export function petNotices(unread: UnreadRooms, waiting: number, tasks: number, errors: number): PetNotices {
  const counts = { waiting, error: errors, task: tasks, dm: 0, group: 0, message: 0 };
  for (const rooms of Object.values(unread)) {
    for (const { kind, chats } of Object.values(rooms)) counts[kind ?? 'message'] += chats;
  }
  return counts;
}
