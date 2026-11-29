import { useEffect, useLayoutEffect, useMemo, useRef, type ReactNode, type Ref } from 'react';
import type { JournalEvent, Task, TaskMessageReceipt } from './api';
import { canvasMessages } from './canvas-i18n';
import { messages, type Language } from './i18n';
import { sessionEventText } from './ManagedSessions';
import { groupTranscript, taskMessageText, useTaskThreadHistory } from './task-thread-history';
import { Button, Disclosure, DisclosureLabel } from './ui';

export interface SendFeedback {
  taskId: string;
  sessionId: string;
  key: string;
  text: string;
  expectedRevision: number;
  committed: boolean;
}

const queued = (event: JournalEvent) => event.kind === 'session.message_queued';
const turnId = (event: JournalEvent) => (event.payload as { turn_id?: unknown } | null)?.turn_id;
function observedMessage(message: SendFeedback, event: JournalEvent) {
  // The queued record is written at the CAS transition. An idempotent readback can
  // return a newer session revision, so compare to the original expected revision.
  return event.aggregate_id === message.sessionId && event.revision === message.expectedRevision + 1 && sessionEventText(event) === message.text;
}

interface Props {
  task: Task;
  connected: boolean;
  observing: boolean;
  generation: number;
  feedback: SendFeedback[];
  recovered: TaskMessageReceipt[];
  language: Language;
  receiptLabel: string;
  acknowledgeLabel: string;
  onAcknowledge: (receipt: TaskMessageReceipt) => void;
  onObserved: (keys: string[]) => void;
  evidence: ReactNode;
  evidenceRef: Ref<HTMLDetailsElement>;
}

export function TaskTranscript({ task, connected, observing, generation, feedback, recovered, language, receiptLabel,
  acknowledgeLabel, onAcknowledge, onObserved, evidence, evidenceRef }: Props) {
  const c = canvasMessages[language], t = messages[language];
  const history = useTaskThreadHistory(task.id, connected, String(generation), observing);
  const { transcript, queuedRecords, displayedTurns, schedulerRecords } = useMemo(() => {
    const queuedRecords = history.events.filter(queued);
    return {
      transcript: groupTranscript(history.events, taskMessageText, 'session.message_queued'),
      queuedRecords,
      displayedTurns: new Set(queuedRecords.map(turnId)),
      schedulerRecords: queuedRecords.filter(event => taskMessageText(event) !== sessionEventText(event)),
    };
  }, [history.events]);
  const observedKeys = feedback.filter(message => message.committed && queuedRecords.some(event => observedMessage(message, event))).map(message => message.key);
  const visibleFeedback = feedback.filter(message =>
    (!history.detached || !message.committed)
    && !queuedRecords.some(event => observedMessage(message, event))
    && !recovered.some(receipt => receipt.request_key === message.key && receipt.session_id === message.sessionId));
  useEffect(() => {
    if (observedKeys.length) onObserved(observedKeys);
  }, [observedKeys, onObserved]);

  const log = useRef<HTMLDivElement>(null);
  const prior = useRef<{ bottom: number; last: string | undefined; before: number | null }>(undefined);
  useLayoutEffect(() => {
    const node = log.current, scroll = node?.closest('.page-scroll');
    if (!(scroll instanceof HTMLElement) || !node || !observing) return;
    const container = scroll.getBoundingClientRect();
    const bottom = node.getBoundingClientRect().bottom - container.top + scroll.scrollTop;
    const last = visibleFeedback.at(-1)?.key ?? history.events.at(-1)?.event_id;
    const previous = prior.current;
    const viewportEnd = scroll.scrollTop + scroll.clientHeight;
    if (previous && last !== previous.last && previous.before === history.before
      && previous.bottom <= viewportEnd + 40 && bottom > viewportEnd) scroll.scrollTop += bottom - viewportEnd + 12;
    prior.current = { bottom, last, before: history.before };
  });

  return <>
    <div className="conversation" aria-busy={history.loading}>
      {history.before !== null && <Button className="text-button" type="button" disabled={history.loading || !connected} onClick={history.loadEarlier}>{c.olderMessages}</Button>}
      {history.detached && <Button type="button" disabled={history.loading || !connected} onClick={history.loadLatest}>{c.latestMessages}</Button>}
      {history.moreRecent && <Button type="button" disabled={!connected} onClick={history.loadRecent}>{c.newerMessages}</Button>}
      {history.error && <div role="alert" className="task-next"><p>{c.historyError}</p><Button type="button" disabled={!connected} onClick={history.retry}>{t.refresh}</Button></div>}
      {history.loading && <p role="status">{c.loadingMessages}</p>}
      {history.replaced && <p role="status">{c.historyWindow}</p>}
      {history.ready && !transcript.length && !recovered.length && !visibleFeedback.length && <p>{c.noMessages}</p>}
      <div className="task-message-log" ref={log} role="log" aria-label={c.conversation}>
        {transcript.map(({first, user, text}) => {
          const submittedHere = user && feedback.find(message => observedMessage(message, first));
          return <article className={user ? 'user-message' : 'agent-message'} key={first.event_id}>
            <p>{text}</p>
            {submittedHere && !submittedHere.committed && <p className="message-observation" role="status">{c.submitting}</p>}
          </article>;
        })}
        {visibleFeedback.map(message => <article className="user-message" key={message.key}>
          <p>{message.text}</p><p className="message-observation" role="status">{message.committed ? c.submitted : c.submitting}</p>
        </article>)}
        {recovered.map(receipt => <article className="user-message" key={receipt.turn_id}>
          {!displayedTurns.has(receipt.turn_id) && <p>{receipt.text}</p>}
          <p role="status">{receiptLabel}</p>
          <Button type="button" onClick={() => onAcknowledge(receipt)}>{acknowledgeLabel}</Button>
        </article>)}
      </div>
    </div>
    {evidence && <Disclosure className="observable-events" ref={evidenceRef}><DisclosureLabel>{c.eventDetails}</DisclosureLabel>
      {schedulerRecords.map(event => <pre key={event.event_id}>{sessionEventText(event)}</pre>)}
      {evidence}
    </Disclosure>}
  </>;
}
