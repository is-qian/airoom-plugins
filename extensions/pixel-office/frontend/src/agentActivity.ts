import type { ActivityEvent, ProjectActivity, Turn as AgentActivity } from '@airoom/sdk/workspace';
type WorkspaceActivity = Pick<ProjectActivity, 'agent_activity' | 'pending_approvals'>;

export function applyActivityEvent<T extends WorkspaceActivity>(state: T, ev: ActivityEvent): T {
  if (ev.type === 'approval_requested') {
    const pending = state.pending_approvals.filter((item) => item.id !== ev.approval.id);
    return { ...state, pending_approvals: [...pending, ev.approval] };
  }
  if (ev.type === 'approval_resolved') {
    return {
      ...state,
      pending_approvals: state.pending_approvals.filter((item) => item.id !== ev.approval_id),
    };
  }

  return { ...state, agent_activity: updateTurns(state.agent_activity ?? [], ev) };
}

function updateTurns(turns: AgentActivity[], ev: Extract<ActivityEvent, { type: 'agent_status_changed' }>) {
  const activity = turns.filter((item) => {
    if (ev.trace_id) return item.trace_id !== ev.trace_id;
    // Legacy events can only identify legacy entries by agent and room.
    if (item.trace_id || item.agent_id !== ev.agent_id) return true;
    return Boolean(ev.room_id && item.room_id !== ev.room_id);
  });
  if (ev.room_id && ev.status !== 'idle' && ev.status !== 'error') {
    activity.push({
      trace_id: ev.trace_id,
      agent_id: ev.agent_id,
      room_id: ev.room_id,
      status: ev.status,
    });
  }
  return activity;
}
