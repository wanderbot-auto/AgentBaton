import { describe, expect, it } from 'vitest';
import type { JournalEvent } from './api';
import { changedProjections, mergeProjections, validEventDelta } from './task-live';

const event = (sequence: number, kind: string, aggregate_id: string) => ({
  sequence, kind, aggregate_id, event_id: String(sequence), revision: sequence, payload: {}, occurred_at: '', source: '',
}) satisfies JournalEvent;

describe('cursor deltas', () => {
  it('rejects resets, gaps, duplicates and stalled bounded pages', () => {
    const batch = { events: [event(8, 'session.update', 's')], next_cursor: 8, sequence: 9, gap: false };
    expect(validEventDelta(batch, 7)).toBe(true);
    expect(validEventDelta({ ...batch, gap: true }, 7)).toBe(false);
    expect(validEventDelta({ ...batch, events: [] }, 7)).toBe(false);
    expect(validEventDelta({ ...batch, events: [...batch.events, ...batch.events] }, 7)).toBe(false);
    expect(validEventDelta({ ...batch, sequence: 6 }, 7)).toBe(false);
  });
  it('coalesces several updates for one session and distinguishes catalog changes', () => {
    const delta = changedProjections([
      event(1, 'session.update', 's'), event(2, 'session.turn_ended', 's'), event(3, 'task.cancelled', 't'),
      event(4, 'goal.node_settled', 'run'), event(5, 'approval.confirmed', 'scope'),
      event(6, 'attempt.dispatch_started', 'other-task'), event(7, 'session.launch_reserved', 'new-session'),
    ]);
    expect([...delta.sessions]).toEqual([['s', 2], ['new-session', 7]]);
    expect([...delta.launched]).toEqual(['new-session']);
    expect([...delta.tasks]).toEqual(['t', 'other-task']);
    expect(delta.catalogChanged).toBe(false);
    expect(delta.goalSequence).toBe(4);
    expect(changedProjections([event(6, 'task.created', 'new')]).catalogChanged).toBe(true);
  });
  it('preserves array and row identity for equal or stale revisions', () => {
    const one = { id: 'one', revision: 2 }, two = { id: 'two', revision: 1 };
    const rows = [one, two];
    expect(mergeProjections(rows, [{ ...one }, { ...two, revision: 0 }])).toBe(rows);
    const updated = mergeProjections(rows, [{ ...one, revision: 3 }]);
    expect(updated[1]).toBe(two);
    expect(updated[0].revision).toBe(3);
  });
});
