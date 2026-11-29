import { render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { JournalEvent } from './api';
import { indexTaskActivity, TaskCard, taskCardProgress } from './TaskCanvas';

const event = (sequence: number, aggregate_id: string, text: string): JournalEvent => ({
  sequence, aggregate_id, event_id: String(sequence), kind: 'session.update', revision: sequence,
  occurred_at: '', source: 'provider_runtime', payload: { update: { kind: { kind: 'agent_text', text } } },
});

describe('Task card activity', () => {
  it('projects retained chunks by bound task and drops another task’s or an unbound session’s text', () => {
    const activity = indexTaskActivity([
      event(1, 'a', 'First verified '), event(2, 'b', 'Unrelated task'), event(3, 'a', 'step'),
      event(4, 'unknown', 'Unbound text'),
    ], new Map([['a', 'task-a'], ['b', 'task-b']]));
    expect(taskCardProgress('running', undefined, activity.get('task-a'), 'en')).toBe('First verified step');
    expect(taskCardProgress('awaiting_approval', undefined, activity.get('task-a'), 'en')).toBe('Review the requested authorization.');
    expect(taskCardProgress('draft', undefined, activity.get('task-a'), 'en')).toBeUndefined();
    expect(activity.size).toBe(2);
  });
  it('exposes title, truthful state and progress with no duplicate draft labels', () => {
    render(<TaskCard id="task" title={'Long task '.repeat(25).trim()} state="draft" stateLabel="Draft" openLabel="Open task" onOpen={vi.fn()} />);
    const card = screen.getByRole('button', { name: /^Open task: Long task/ });
    expect(card).toHaveAccessibleDescription('Draft');
    expect(card).toHaveTextContent('Draft');
    expect(card).not.toHaveTextContent(/Goal recorded|Not dispatched/);
  });
});
