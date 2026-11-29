import { memo, useId } from 'react';
import type { JournalEvent, Task } from './api';
import { canvasMessages } from './canvas-i18n';
import type { Language } from './i18n';
import type { ManagedSession } from './session-api';
import { sessionEventText } from './ManagedSessions';
import { Button, Title } from './ui';

export interface TaskActivity {
  latest?: string;
  sequence: number;
}

export function indexTaskActivity(events: JournalEvent[], sessionTasks: ReadonlyMap<string, string>) {
  const activity = new Map<string, TaskActivity & { sessionId: string; receiving: boolean }>();
  for (const event of events) {
    const taskId = sessionTasks.get(event.aggregate_id);
    if (!taskId) continue;
    const previous = activity.get(taskId);
    if (event.sequence <= (previous?.sequence ?? 0)) continue;
    if (event.kind === 'session.message_queued') {
      activity.set(taskId, { sequence: event.sequence, sessionId: event.aggregate_id, receiving: false });
    } else if (event.kind === 'session.update') {
      const text = sessionEventText(event);
      if (!text) continue;
      const prefix = previous?.receiving && previous.sessionId === event.aggregate_id ? previous.latest ?? '' : '';
      activity.set(taskId, { latest: (prefix + text).slice(0, 360), sequence: event.sequence, sessionId: event.aggregate_id, receiving: true });
    }
  }
  return activity;
}

export function taskCardProgress(state: string, session: ManagedSession | undefined, activity: TaskActivity | undefined, language: Language) {
  const c = canvasMessages[language];
  switch (state) {
    case 'draft': if (!session) return undefined; break;
    case 'awaiting_approval': return c.cardApproval;
    case 'awaiting_acceptance': return c.reviewReason;
    case 'blocked': return c.blockedReason;
    case 'outcome_unknown': return session?.last_error === 'daemon_restart_requires_reconciliation' ? c.taskRestartUnknown : c.taskSessionUnknown;
    case 'cancel_requested': return c.cardStopping;
    case 'failed': return c.cardFailed;
  }
  if (state === 'running' || state === 'ready' || state === 'draft' && session) {
    if (session?.state === 'failed' || session?.turn_state === 'failed') return c.cardTurnFailed;
    if (activity?.latest?.trim()) return activity.latest.trim();
    if (session?.turn_state === 'completed') return c.replyRecorded;
    if (session?.turn_state === 'running' || session?.turn_state === 'pending') return c.cardWaiting;
  }
  return activity?.latest?.trim();
}

export const TaskCard = memo(function TaskCard({ id, title, state, stateLabel, progress, project, agent, openLabel, onOpen }: {
  id: Task['id']; title: string; state: string; stateLabel: string; progress?: string;
  project?: string; agent?: string; openLabel: string; onOpen: (id: string) => void;
}) {
  const description = useId();
  return <Button className="task-card" data-testid="task-card" data-task-id={id} onClick={() => onOpen(id)}
    aria-label={`${openLabel}: ${title}`} aria-describedby={description}>
    <Title order={2} title={title}>{title}</Title>
    <div className="card-observation" id={description}>
      <span className={`task-state state-${state}`}><span className="status-dot" />{stateLabel}</span>
      {progress && <p className="card-progress">{progress}</p>}
    </div>
    {(project || agent) && <p className="card-footer">{[project, agent].filter(Boolean).join(' · ')}</p>}
  </Button>;
});
