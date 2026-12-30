import test from 'node:test';
import assert from 'node:assert/strict';
import { petActivity, petNotices } from '../src/activity.ts';

test('work takes precedence over approvals and counts preserve room kinds', () => {
  const waiting = { pending_ids: ['a'], agent_activity: [{ status: 'waiting_approval' }] };
  const busy = { pending_ids: [], agent_activity: [{ status: 'thinking' }] };
  assert.equal(petActivity({}).mood, 'idle');
  assert.equal(petActivity({ waiting }).mood, 'waiting');
  assert.deepEqual(petActivity({ busy, waiting }), { mood: 'busy', waiting: 1 });
  const unread = { a: { direct: { kind: 'dm', chats: 2 }, room: { kind: 'group', chats: 1 } } };
  assert.deepEqual(petNotices(unread, 3, 4, 5), { dm: 2, group: 1, message: 0, waiting: 3, task: 4, error: 5 });
});
