import type { EventBatch, JournalEvent } from './api';

export function validEventDelta(batch: EventBatch, cursor: number) {
  if (!batch || batch.gap || !Array.isArray(batch.events) || batch.events.length > 100
    || !Number.isSafeInteger(batch.sequence) || batch.sequence < cursor
    || !Number.isSafeInteger(batch.next_cursor) || batch.next_cursor > batch.sequence
    || batch.next_cursor !== (batch.events.at(-1)?.sequence ?? cursor)
    || (batch.events.length === 0 && batch.sequence > cursor)) return false;
  return batch.events.every((event, index) => event && Number.isSafeInteger(event.sequence)
    && event.sequence > (batch.events[index - 1]?.sequence ?? cursor) && typeof event.kind === 'string'
    && Number.isSafeInteger(event.revision) && event.revision >= 0
    && typeof event.event_id === 'string' && typeof event.aggregate_id === 'string');
}

export function changedProjections(events: JournalEvent[]) {
  const tasks = new Set<string>(), sessions = new Map<string, number>(), launched = new Set<string>();
  let catalogChanged = false, goalSequence = 0;
  for (const event of events) {
    if (event.kind.startsWith('task.') || event.kind.startsWith('attempt.') || event.kind === 'factory.task_cancel_requested') tasks.add(event.aggregate_id);
    if (event.kind.startsWith('session.')) sessions.set(event.aggregate_id, Math.max(event.revision, sessions.get(event.aggregate_id) ?? 0));
    if (event.kind === 'session.launch_reserved') launched.add(event.aggregate_id);
    if (event.kind.startsWith('goal.')) goalSequence = event.sequence;
    if (event.kind === 'task.created' || event.kind.startsWith('project.') || event.kind.startsWith('connection.')) catalogChanged = true;
  }
  return { tasks, sessions, launched, catalogChanged, goalSequence };
}

export function mergeProjections<T extends { id: string; revision: number }>(current: T[], updates: T[], append = false) {
  const byId = new Map(updates.map(record => [record.id, record]));
  let changed = false;
  const next = current.map(record => {
    const update = byId.get(record.id);
    byId.delete(record.id);
    if (!update || update.revision <= record.revision) return record;
    changed = true;
    return update;
  });
  if (append && byId.size) return [...next, ...byId.values()];
  return changed ? next : current;
}

/** Full membership comes from the catalog. Keep newer readbacks of members and
 * always apply the current catalog binding at equal revisions. The caller drops floors on a rewind. */
export function reconcileProjections<T extends { id: string; revision: number }>(current: T[], fresh: T[]) {
  const previous = new Map(current.map(record => [record.id, record]));
  const next = fresh.map(record => {
    const known = previous.get(record.id);
    return known && known.revision > record.revision ? known : record;
  });
  return next.length === current.length && next.every((record, index) => current[index] === record) ? current : next;
}
