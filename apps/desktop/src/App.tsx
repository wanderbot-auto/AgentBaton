import { Alert, AppShell, Tabs } from '@mantine/core';
import { Button, Code, Disclosure, DisclosureLabel, Input, Select, SelectOption, Textarea, Title } from './ui';
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { api, DaemonError, acknowledgeTaskMessage, resolveTaskMessage, taskAllowsExecution, type JournalEvent, type Task, type Project, type TaskMessageReceipt, type PendingTaskMessage } from './api';
import { initialLanguage, messages, type Language } from './i18n';
import { canvasMessages } from './canvas-i18n';
import { Projects } from './Projects';
import { TaskCodeWorkspace } from './TaskCodeWorkspace';
import { TaskExperienceProposal } from './TaskExperienceProposal';
import {RecoveryBanner,useRecoveryCenter} from './RecoveryCenter';
import { ManagedSessions } from './ManagedSessions';
import { sessionApi, type ManagedSession, type NamedConnection } from './session-api';
import { sessionMessages } from './session-i18n';
import { useInlineNavigation, type InlinePage } from './useInlineNavigation';
import { useHostRegistrationSession } from './Hosts';
import { CapabilitiesPage } from './CapabilitiesPage';
import { SettingsPanel, type SettingsSection } from './SettingsPanel';
import { ArtifactValidation } from './ArtifactValidation';
import { DataContractValidation } from './DataContractValidation';
import { CommandValidation } from './CommandValidation';
import { GoalPlanning } from './GoalPlanning';
import { TaskActions, type TaskAction } from './TaskActions';
import { taskActionsMessages } from './task-actions-i18n';
import { TaskPlanSummary } from './TaskPlanSummary';
import { QuickConversation } from './QuickConversation';
import { StandaloneConversations } from './StandaloneConversations';
import { standaloneConversationMessages } from './standalone-conversations-i18n';
import { TaskIntegration } from './TaskIntegration';
import { FactoryRuntime } from './FactoryRuntime';
import { Icon, type IconName } from './Icons';
import { earlierEventWindow, type WindowReplacement } from './event-window';
import { TaskNotifications } from './TaskNotifications';
import { TaskComposer, TaskDrafts } from './TaskComposer';
import { TaskTranscript, type SendFeedback } from './TaskTranscript';
import { indexTaskActivity, TaskCard, taskCardProgress } from './TaskCanvas';
import { changedProjections, mergeProjections, reconcileProjections, validEventDelta } from './task-live';
import { goalGraphApi } from './goal-graph-api';
import { graphDetailsShape, graphSummaryMeetsFloor, graphSummaryShape } from './goal-graph-guards';
import { goalExecutionApi, goalRunShape } from './goal-execution-api';
import { goalApi } from './goal-api';

type View = 'tasks' | 'capabilities' | 'history' | 'quick';
type Filter = 'all' | 'active' | 'attention' | 'drafts' | 'done';
type Tab = 'conversation' | 'artifacts' | 'details';
type GoalRunTarget = { scopeId: string; runId: string; graph: boolean };
const activeStates = new Set(['queued', 'running', 'starting', 'ready']);
const attentionStates = new Set(['outcome_unknown', 'unknown', 'cancel_requested', 'failed', 'awaiting_approval', 'awaiting_acceptance', 'blocked']);
const finishedStates = new Set(['accepted', 'cancelled', 'failed', 'execution_succeeded', 'validation_passed']);

const recordedSessionStates: readonly ManagedSession['state'][] = [
  'starting', 'ready', 'running', 'cancel_requested', 'stopped', 'outcome_unknown', 'failed',
];
const recordedTurnLabels = {
  idle: 'idle', pending: 'queuedMessage', running: 'running', cancel_requested: 'cancel_requested',
  completed: 'completed', ended: 'ended', failed: 'failed', outcome_unknown: 'outcome_unknown',
} as const satisfies Record<string, keyof typeof sessionMessages.en>;

function recordedSessionState(session: ManagedSession, language: Language) {
  const t = sessionMessages[language];
  const process = recordedSessionStates.includes(session.state) ? t[session.state] : `${t.unknown}: ${session.state}`;
  const turn = session.turn_state;
  if (!turn) return process;
  if (turn === 'cancelled') return `${process} · ${language === 'zh' ? '本轮已取消' : 'Turn cancelled'}`;
  if (turn === 'interrupted') return `${process} · ${language === 'zh' ? '本轮已中断' : 'Turn interrupted'}`;
  const turnLabel = Object.hasOwn(recordedTurnLabels, turn)
    ? t[recordedTurnLabels[turn as keyof typeof recordedTurnLabels]]
    : `${t.unknown}: ${turn}`;
  return `${process} · ${turnLabel}`;
}

export function App() {
  const [language, setLanguage] = useState<Language>(initialLanguage);
  const t = messages[language], c = canvasMessages[language];
  const [view, setView] = useState<View>('tasks');
  const { active: page, visits: pageVisits, open: openPage, back: backPage, backToBase, clear: clearPages, scrollRef } = useInlineNavigation();
  const [settingsSection, setSettingsSection] = useState<SettingsSection>('general');
  const recovery=useRecoveryCenter(page === 'settings');
  const hostRegistration = useHostRegistrationSession();
  const [taskIntent,setTaskIntent] = useState<{taskId:string;projectId:string|undefined;action:TaskAction;key:string;goalRun?:GoalRunTarget}|null>(null);
  const [detailsTaskId,setDetailsTaskId]=useState<string>();
  const [filter, setFilter] = useState<Filter>('all');
  const [tab, setTab] = useState<Tab>('conversation');
  const focusNextTab = useRef(false);
  const [query, setQuery] = useState('');
  const [tasks, setTasks] = useState<Task[]>([]);
  const [taskSnapshotLimited, setTaskSnapshotLimited] = useState(false);
  const [taskPageCursor, setTaskPageCursor] = useState<string | null>(null);
  const loadedOlderTasks = useRef(false);
  const snapshotSequence = useRef<number | null>(null);
  const liveCursor = useRef<number | null>(null);
  const liveRead = useRef(false);
  const journalTail = useRef(0);
  const readsNeedReconciliation = useRef(false);
  const [journalGeneration, setJournalGeneration] = useState(0);
  const [goalEventSequence, setGoalEventSequence] = useState(0);
  const currentTasks = useRef(tasks); currentTasks.current = tasks;
  const latestTaskIds = useRef(new Set<string>());
  const [loadingTaskPage, setLoadingTaskPage] = useState(false);
  const [projects, setProjects] = useState<Project[]>([]);
  const [connections, setConnections] = useState<NamedConnection[]>([]);
  const [sessions, setSessions] = useState<ManagedSession[]>([]);
  const [projectId, setProjectId] = useState('');
  const [events, setEvents] = useState<JournalEvent[]>([]);
  const journalEvents = useRef(events);
  const commitEvents = useCallback((next: JournalEvent[]) => {
    journalEvents.current = next;
    setEvents(next);
  }, []);
  const [earliestCursor, setEarliestCursor] = useState(0);
  const [nextEventCursor, setNextEventCursor] = useState(0);
  const [eventPageMore, setEventPageMore] = useState(false);
  const [windowReplacement, setWindowReplacement] = useState<WindowReplacement>(null);
  const [byteLimitedPage, setByteLimitedPage] = useState(false);
  const [tasksFresh, setTasksFresh] = useState(false);
  const [sessionsFresh, setSessionsFresh] = useState(false);
  const [eventsFresh, setEventsFresh] = useState(false);
  const [eventGapObserved, setEventGapObserved] = useState(false);
  const [eventSequence, setEventSequence] = useState<number | null>(null);
  const [focusedEventId, setFocusedEventId] = useState<string>();
  const [focusedEventRequest, setFocusedEventRequest] = useState(0);
  const eventRequestCursor = useRef<number | undefined>(undefined);
  const [selectedId, setSelectedId] = useState<string>();
  const [status, setStatus] = useState<'connecting' | 'connected' | 'disconnected'>('connecting');
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [sendBusy,setSendBusy]=useState(false);
  const sendBusyRef=useRef(false);
  const changeSendBusy=useCallback((value:boolean)=>{sendBusyRef.current=value;setSendBusy(value);},[]);
  const [drafts] = useState(() => new TaskDrafts());
  const [sendError, setSendError] = useState<{ taskId: string; text: string }>();
  const [sendFeedback, setSendFeedback] = useState<SendFeedback[]>([]);
  const [threadRefresh, setThreadRefresh] = useState<{ taskId: string; version: number }>();
  const observedMessages = useCallback((keys: string[]) => {
    setSendFeedback(current => current.filter(message => !keys.includes(message.key)));
  }, []);
  const [quickSummary, setQuickSummary] = useState('');
  const [quickSummaryProject,setQuickSummaryProject] = useState<string|undefined>(undefined);
  const [conversionSummary, setConversionSummary] = useState('');
  const [conversionProject,setConversionProject] = useState<string|undefined>(undefined);
  const [conversionSource,setConversionSource] = useState<string>();
  const [recoveredMessages, setRecoveredMessages] = useState<TaskMessageReceipt[]>([]);
  const [pendingMessages, setPendingMessages] = useState<PendingTaskMessage[]>([]);
  const [confirmDiscard, setConfirmDiscard] = useState<string>();
  const [messageRecoveryUnavailable, setMessageRecoveryUnavailable] = useState(false);
  const [uncertainSessions, setUncertainSessions] = useState<Set<string>>(() => new Set());
  const createKey = useRef<string | null>(null);
  const cancelRequests = useRef(new Map<string, { task: Task; key: string }>());
  const messageKeys = useRef(new Map<string, string>());
  const refreshSequence = useRef(0);
  const eventReadSequence = useRef(0);
  const [refreshing, setRefreshing] = useState(false);
  const reconnectFailures = useRef(0);
  const composer = useRef<HTMLTextAreaElement>(null);
  const sessionDetails = useRef<HTMLDetailsElement>(null);
  const taskTitle = useRef<HTMLHeadingElement>(null);
  const [taskOpenRequest, setTaskOpenRequest] = useState(0);
  const returningTask = useRef<string | undefined>(undefined);
  const workspaceScroll = useRef(0);
  const tabScroll = useRef(new Map<Tab, number>());
  const restoreTab = useRef<Tab | null>(null);
  const selected = tasks.find(task => task.id === selectedId);
  const visibleTaskId = selected?.id;
  const closeTask = useCallback(() => {
    returningTask.current = selectedId;
    setSelectedId(undefined);
  }, [selectedId]);
  useLayoutEffect(() => {
    if (visibleTaskId) {
      if (scrollRef.current) scrollRef.current.scrollTop = 0;
      taskTitle.current?.focus({ preventScroll: true });
    } else if (returningTask.current) {
      const cards = scrollRef.current?.querySelectorAll<HTMLButtonElement>('.task-card');
      const card = Array.from(cards ?? []).find(item => item.dataset.taskId === returningTask.current);
      returningTask.current = undefined;
      if (scrollRef.current) scrollRef.current.scrollTop = workspaceScroll.current;
      if (card) card.focus({ preventScroll: true });
      else scrollRef.current?.focus({ preventScroll: true });
    }
  }, [visibleTaskId, taskOpenRequest, scrollRef]);
  useLayoutEffect(() => {
    if (page || restoreTab.current !== tab || !scrollRef.current) return;
    restoreTab.current = null;
    scrollRef.current.scrollTop = tabScroll.current.get(tab) ?? 0;
    if (focusNextTab.current) {
      focusNextTab.current = false;
      document.getElementById('tab-' + tab)?.focus({ preventScroll: true });
    }
  }, [tab, page, scrollRef]);
  function changeTaskTab(next: Tab) {
    if (next !== tab) {
      tabScroll.current.set(tab, scrollRef.current?.scrollTop ?? 0);
      restoreTab.current = next;
      setTab(next);
    }
    if (next === 'details') setDetailsTaskId(selectedId);
  }
  useEffect(()=>{setTaskIntent(null);setDetailsTaskId(undefined);setConfirmDiscard(undefined);},[selectedId]);
  const selectedSessions = useMemo(() => sessions.filter(session => session.task_id === selectedId), [sessions, selectedId]);
  const readySessions=selectedSessions.filter(session=>session.state==='ready'&&session.project_id===selected?.project_id);
  const readySession=!messageRecoveryUnavailable&&selected&&taskAllowsExecution(selected)&&readySessions.length===1?readySessions[0]:undefined;
  const uncertainTaskSend = selectedSessions.some(session => uncertainSessions.has(session.id));
  const uncertainCurrent=useRef(uncertainSessions);uncertainCurrent.current=uncertainSessions;
  const selectionGeneration=useRef({id:selectedId,epoch:0});
  if(selectionGeneration.current.id!==selectedId)selectionGeneration.current={id:selectedId,epoch:selectionGeneration.current.epoch+1};
  const sendLock=useRef(false);
  const currentTask=useRef(selected);currentTask.current=selected;
  const currentSessions=useRef(sessions);currentSessions.current=sessions;
  const currentStatus=useRef(status);currentStatus.current=status;
  const stateText = (state: string) => Object.hasOwn(c.phases, state) ? c.phases[state as keyof typeof c.phases]
    : Object.hasOwn(t, state) ? t[state as keyof typeof t] : t.unknown;
  const connectionById = useMemo(() => new Map(connections.map(record => [record.id, record])), [connections]);
  const projectById = useMemo(() => new Map(projects.map(project => [project.id, project])), [projects]);
  const { sessionByTask, taskBySession, outcomesUnknown } = useMemo(() => {
    const sessionByTask = new Map<string, ManagedSession>(), taskBySession = new Map<string, string>();
    const outcomesUnknown = new Set<string>();
    for (const session of sessions) {
      taskBySession.set(session.id, session.task_id);
      if (session.state === 'outcome_unknown' || session.turn_state === 'outcome_unknown') outcomesUnknown.add(session.task_id);
      const prior = sessionByTask.get(session.task_id);
      if (!prior || session.updated_at > prior.updated_at) sessionByTask.set(session.task_id, session);
    }
    return { sessionByTask, taskBySession, outcomesUnknown };
  }, [sessions]);
  const observedState = (task: Task) => (task.state === 'running' || task.state === 'draft') && outcomesUnknown.has(task.id) ? 'outcome_unknown' : task.state;
  const recentSession = selected ? sessionByTask.get(selected.id) : undefined;
  const selectedConnection = connectionById.get(readySession?.connection_id ?? recentSession?.connection_id ?? '');
  const taskActivity = useMemo(() => indexTaskActivity(events, taskBySession), [events, taskBySession]);
  const [goalPhase, setGoalPhase] = useState<{ taskId: string; state: string; target: GoalRunTarget; artifacts?: string[]; blocker?: string; expired?: boolean }>();
  const selectedTask = useRef(selected);
  selectedTask.current = selected;
  const runningTaskId = selected?.state === 'running' ? selected.id : undefined;
  useEffect(() => {
    if (!runningTaskId || status !== 'connected') return;
    let active = true;
    void Promise.allSettled([goalGraphApi.list(runningTaskId), goalExecutionApi.list(runningTaskId)]).then(async ([graphs, legacy]) => {
      const task = selectedTask.current;
      if (!active || task?.id !== runningTaskId) return;
      const graphRuns = graphs.status === 'fulfilled' && Array.isArray(graphs.value) ? graphs.value.filter(row => graphSummaryShape(row, task)) : [];
      const currentRuns = [
        ...graphRuns.map(row => row.run),
        ...(legacy.status === 'fulfilled' && Array.isArray(legacy.value) ? legacy.value.filter(row => goalRunShape(row, task)) : []),
      ];
      const current = currentRuns.sort((a,b) => b.created_at.localeCompare(a.created_at))[0];
      if (!current || ['cancelled','accepted'].includes(current.state)) { setGoalPhase(undefined); return; }
      const summary = graphRuns.find(row => row.run.id === current.id);
      const target = { scopeId: current.scope_id, runId: current.id, graph: !!summary };
      setGoalPhase({ taskId: task.id, state: current.state, target });
      if (!summary || !['awaiting_acceptance','blocked'].includes(summary.run.state)) return;
      try {
        const [detail, scopes] = await Promise.all([goalGraphApi.get(summary.run.id), goalApi.scopesList(task.id)]);
        const scope = Array.isArray(scopes) ? scopes.find(row => row.id === summary.run.scope_id && row.task_id === task.id && row.project_id === task.project_id) : undefined;
        if (!active || !scope || detail?.run.id !== summary.run.id || detail.run.state !== summary.run.state
          || !graphDetailsShape(detail, task, scope) || !graphSummaryMeetsFloor(detail, summary)) return;
        const artifacts = [...new Set(detail.candidates.filter(item => item.plan_revision === detail.run.plan_revision)
          .flatMap(item => item.artifacts.map(artifact => artifact.relative_path)))].slice(0, 6);
        const blocker = detail.nodes.find(item => item.plan_revision === detail.run.plan_revision && item.blocked_reason)?.blocked_reason ?? undefined;
        setGoalPhase({ taskId: task.id, state: detail.run.state, target, artifacts, blocker, expired: scope.expires_at_ms <= Date.now() });
      } catch { /* Keep the verified run state when its optional detail is unavailable. */ }
    });
    return () => { active = false; };
  }, [runningTaskId, status, goalEventSequence]);
  const runBrief = runningTaskId && goalPhase?.taskId === runningTaskId ? goalPhase : undefined;
  const taskPhase = selected && (observedState(selected) === 'outcome_unknown' ? 'outcome_unknown' : runBrief?.state ?? selected.state);
  const needsRecovery = taskPhase === 'outcome_unknown' || uncertainTaskSend;
  const canCompose = !!readySession && !needsRecovery && (taskPhase === 'draft' || taskPhase === 'running');
  const refresh = useCallback(async (silent = false) => {
    const request = ++refreshSequence.current;
    const eventRequest = ++eventReadSequence.current;
    const isCurrent = () => request === refreshSequence.current;
    const eventIsCurrent = () => isCurrent() && eventRequest === eventReadSequence.current;
    setRefreshing(true);
    setTasksFresh(false); setSessionsFresh(false); setEventsFresh(false);
    if (!silent) setStatus('connecting');
    try {
      const snapshot = await api.snapshot(silent);
      if (!isCurrent()) return;
      const messageRecovery = snapshot.task_message_recovery;
      if (messageRecovery) {
        setMessageRecoveryUnavailable('error' in messageRecovery);
        if (!('error' in messageRecovery)) {
          setPendingMessages(messageRecovery.pending_requests ?? []);
          setRecoveredMessages(messageRecovery.recovered);
          setUncertainSessions(new Set([
            ...messageRecovery.pending_sessions,
            ...messageRecovery.recovered.map(receipt => receipt.session_id),
          ]));
        }
      }
      const rewound = liveCursor.current !== null && snapshot.sequence < liveCursor.current;
      if (rewound) { setJournalGeneration(value => value + 1); setSendFeedback([]); }
      snapshotSequence.current = snapshot.sequence;
      liveCursor.current = snapshot.sequence;
      setGoalEventSequence(snapshot.sequence);
      const nextTaskPage = snapshot.tasks_next_cursor ?? null;
      const keepOlder = !rewound && nextTaskPage !== null && loadedOlderTasks.current;
      if (!keepOlder) {
        loadedOlderTasks.current = false;
        setTaskPageCursor(nextTaskPage);
      }
      const freshIds = new Set(snapshot.tasks.map(task => task.id));
      latestTaskIds.current = freshIds;
      setTaskSnapshotLimited(nextTaskPage !== null);
      setTasks(current => {
        if (rewound) return snapshot.tasks;
        const reconciled = reconcileProjections(current, snapshot.tasks);
        if (nextTaskPage === null) return reconciled;
        const selectedTaskId = selectionGeneration.current.id;
        return [...reconciled, ...current.filter(task => !freshIds.has(task.id) && (keepOlder || task.id === selectedTaskId))];
      });
      setTasksFresh(true);
      setStatus('connected');
      const failures: string[] = [];
      let disconnected = false;
      function readFailure(error: unknown, affectsConnection: boolean) {
        if (!isCurrent()) return;
        failures.push(error instanceof Error ? error.message : String(error));
        if (affectsConnection && (!(error instanceof DaemonError) || ['AUTH_REQUIRED', 'PROVIDER_DISCONNECTED'].includes(error.code))) {
          disconnected = true;
        }
      }
      async function read<T>(load: () => Promise<T>, apply: (value: T) => void, affectsConnection = false) {
        try {
          const value = await load();
          if (isCurrent()) apply(value);
        } catch (error) { readFailure(error, affectsConnection); }
      }
      async function readHistory() {
        const latest = Math.max(0, snapshot.sequence - 100);
        const pinned = eventRequestCursor.current;
        let cursor = pinned ?? latest;
        function resetCursor() {
          if (eventIsCurrent()) {
            eventRequestCursor.current = undefined;
            setEventGapObserved(true);
          }
          cursor = latest;
        }
        try {
          if (rewound || cursor > snapshot.sequence) resetCursor();
          let batch;
          try {
            batch = await api.events(cursor);
          } catch (error) {
            if (!eventIsCurrent() || !(error instanceof DaemonError) || error.code !== 'STALE_REVISION' || cursor === latest) throw error;
            resetCursor();
            batch = await api.events(cursor);
          }
          if (batch.gap && cursor !== latest && eventIsCurrent()) {
            resetCursor();
            batch = await api.events(cursor);
          }
          if (!eventIsCurrent()) return;
          setEventSequence(batch.sequence);
          commitEvents(earlierEventWindow(batch.events, []).events); setWindowReplacement(null); setByteLimitedPage(!!batch.byte_limited); setEarliestCursor(cursor);
          journalTail.current = batch.next_cursor;
          setNextEventCursor(batch.next_cursor); setEventPageMore(batch.next_cursor < batch.sequence);
          setEventsFresh(!batch.gap);
          if (batch.gap) { setEventGapObserved(true); failures.push(messages[language].eventGap); }
        } catch (error) {
          if (eventIsCurrent()) readFailure(error, false);
        }
      }
      const selectedTaskId = selectionGeneration.current.id;
      await Promise.all([
        readHistory(),
        read(api.projectsList, setProjects),
        read(sessionApi.connectionsList, setConnections),
        read(sessionApi.sessionsList, records => { setSessions(current => rewound ? records : reconcileProjections(current, records)); setSessionsFresh(true); }, true),
        nextTaskPage && selectedTaskId && !freshIds.has(selectedTaskId)
          ? read(() => api.taskGet(selectedTaskId), task => setTasks(current => {
            if (task.id !== selectedTaskId || selectionGeneration.current.id !== selectedTaskId) return current;
            return current.some(row => row.id === task.id)
              ? current.map(row => row.id === task.id && row.revision <= task.revision ? task : row)
              : [...current, task];
          }))
          : undefined,
      ]);
      if (!isCurrent()) return;
      if (disconnected) {
        reconnectFailures.current += 1;
        setStatus('disconnected');
      } else {
        reconnectFailures.current = 0;
      }
      readsNeedReconciliation.current = failures.length > 0;
      setError(failures.join(' '));
    } catch (error) {
      if (!isCurrent()) return;
      reconnectFailures.current += 1;
      setStatus('disconnected');
      setError(error instanceof Error ? error.message : String(error));
    } finally {
      if (isCurrent()) setRefreshing(false);
    }
  }, [language, commitEvents]);
  const observeChanges = useCallback(async () => {
    if (liveRead.current) return;
    const cursor = liveCursor.current;
    const request = refreshSequence.current;
    const current = () => request === refreshSequence.current;
    if (cursor === null || readsNeedReconciliation.current) { await refresh(true); return; }
    liveRead.current = true;
    try {
      const batch = await api.events(cursor);
      if (!current()) return;
      if (!validEventDelta(batch, cursor)) {
        await refresh(true);
        return;
      }
      if (!batch.events.length) return;
      const changes = changedProjections(batch.events);
      if (changes.catalogChanged || changes.tasks.size + changes.sessions.size > 12) {
        await refresh(true);
        return;
      }
      const knownTasks = new Set(currentTasks.current.map(task => task.id));
      const [taskUpdates, sessionUpdates] = await Promise.all([
        Promise.all([...changes.tasks].filter(id => knownTasks.has(id)).map(id => api.taskGet(id))),
        Promise.all([...changes.sessions].map(async ([id, revision]) => {
          const record = await sessionApi.sessionsGet(id);
          const previous = currentSessions.current.find(session => session.id === id);
          if (record?.id !== id || !record.task_id || !Number.isSafeInteger(record.revision) || record.revision < revision
            || previous && previous.task_id !== record.task_id) throw new Error('Invalid session observation');
          return record;
        })),
      ]);
      const launchedTasks = new Set(sessionUpdates.filter(record => changes.launched.has(record.id)
        && knownTasks.has(record.task_id) && !changes.tasks.has(record.task_id)).map(record => record.task_id));
      if (launchedTasks.size) taskUpdates.push(...await Promise.all([...launchedTasks].map(id => api.taskGet(id))));
      if (!current()) return;
      liveCursor.current = batch.next_cursor;
      if (taskUpdates.length) setTasks(previous => mergeProjections(previous, taskUpdates));
      if (sessionUpdates.length) setSessions(previous => mergeProjections(previous, sessionUpdates, true));
      if (changes.goalSequence) setGoalEventSequence(changes.goalSequence);
      if (eventRequestCursor.current !== undefined) return;
      const previous = journalEvents.current;
      const unseen = batch.events.filter(event => event.sequence > (previous.at(-1)?.sequence ?? 0));
      if (unseen.length) {
        const skippedPage = journalTail.current < cursor;
        const window = earlierEventWindow(unseen, skippedPage ? [] : previous);
        commitEvents(window.replaced || skippedPage ? unseen : [...previous, ...unseen]);
        if (window.replaced || skippedPage) {
          setEarliestCursor(unseen[0].sequence - 1);
          setWindowReplacement(window.reason);
          if (skippedPage) setEventGapObserved(true);
        }
      }
      journalTail.current = Math.max(journalTail.current, batch.next_cursor);
      setEventSequence(batch.sequence);
      setNextEventCursor(batch.next_cursor);
      setEventPageMore(batch.next_cursor < batch.sequence);
      setByteLimitedPage(!!batch.byte_limited);
    } catch {
      if (current()) await refresh(true);
    } finally { liveRead.current = false; }
  }, [refresh, commitEvents]);

  useEffect(() => { void refresh(); }, [refresh]);
  const pollWhileConnected = !!selectedId || tasks.some(task => activeStates.has(task.state) || task.state === 'cancel_requested');
  useEffect(() => {
    if (refreshing || busy || sendBusy || loadingTaskPage || status === 'connecting') return;
    if (status === 'connected' && page) return;
    let active = true;
    let timer: ReturnType<typeof setTimeout>;
    const delay = status === 'disconnected'
      ? 1500 * 2 ** Math.min(Math.max(0, reconnectFailures.current - 1), 3)
      : pollWhileConnected ? 1500 : 5000;
    function schedule() {
      timer = setTimeout(async () => {
        if (status === 'disconnected') await refresh(true);
        else await observeChanges();
        if (active) schedule();
      }, delay);
    }
    schedule();
    return () => { active = false; clearTimeout(timer); };
  }, [pollWhileConnected, status, busy, sendBusy, page, refreshing, loadingTaskPage, refresh, observeChanges]);
  useEffect(() => {
    document.documentElement.lang = language === 'zh' ? 'zh-CN' : 'en';
    try { localStorage.setItem('agentbaton.language', language); } catch { /* UI storage failure never changes execution authority. */ }
  }, [language]);
  const releaseHistoryPage = useCallback(() => {
    if (eventRequestCursor.current === undefined) return;
    eventRequestCursor.current = undefined;
    void refresh(true);
  }, [refresh]);
  const newTask = useCallback(() => {
    releaseHistoryPage();
    setView('tasks'); setSelectedId(undefined); drafts.write(undefined, ''); setTab('conversation'); clearPages(); createKey.current = null;
    setTimeout(() => composer.current?.focus(), 0);
  }, [clearPages, drafts, releaseHistoryPage]);
  useEffect(() => {
    function shortcut(event: KeyboardEvent) {
      if (event.defaultPrevented || document.querySelector('[role="dialog"][aria-modal="true"]')) return;
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') { event.preventDefault(); setQuery(''); openPage('search'); return; }
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'n') { event.preventDefault(); newTask(); return; }
      if (event.key === 'Escape' && page) { event.preventDefault(); backPage(); return; }
      if (event.key === 'Escape' && selectedId && !(event.target instanceof HTMLInputElement || event.target instanceof HTMLTextAreaElement)) closeTask();
    }
    document.addEventListener('keydown', shortcut);
    return () => document.removeEventListener('keydown', shortcut);
  }, [page, selectedId, newTask, openPage, backPage, closeTask]);
  function errorText(error: unknown) {
    return (error instanceof Error ? error.message : String(error))
      + (error instanceof DaemonError && error.sideEffectState === 'unknown' ? ` ${t.sideEffectUnknown}` : '');
  }
  function showError(error: unknown) { setError(errorText(error)); }
  async function createTask(input: string, fromSummary = false, projectOverride?: string) {
    const text = input.trim();
    if (!text || busy || status !== 'connected') return;
    setBusy(true); setError(''); createKey.current ??= crypto.randomUUID();
    try {
      const targetProject = projectOverride ?? projectId;
      const task = targetProject ? await api.create(text, createKey.current, targetProject) : await api.create(text, createKey.current);
      createKey.current = null; if (fromSummary) { setQuickSummary(''); setQuickSummaryProject(undefined); }
      else drafts.clearIfUnchanged(undefined, input);
      workspaceScroll.current = scrollRef.current?.scrollTop ?? 0;
      tabScroll.current.clear(); restoreTab.current = null;
      setSelectedId(task.id); setView('tasks'); setTab('conversation'); clearPages();
      await refresh();
    } catch (e) { showError(e); }
    finally { setBusy(false); }
  }
  async function sendTaskText(observedTask:Task,text:string,clearComposer=false) {
    const observed=readySession;
    if (!canCompose || !observed || !Number.isSafeInteger(observed.revision) || observed.revision<1 || currentTask.current?.id!==observedTask.id || !text.trim() || busy || sendBusyRef.current || sendLock.current || status!=='connected' || uncertainTaskSend) return;
    const selectionEpoch=selectionGeneration.current.epoch;
    sendLock.current=true;changeSendBusy(true);setError('');
    setSendError(current => current?.taskId === observedTask.id ? undefined : current);
    const taskStamp=(task:Task)=>JSON.stringify([task.id,task.project_id,task.revision,task.spec_revision,task.state,task.goal]);
    const sessionStamp=(session:ManagedSession)=>JSON.stringify([session.id,session.task_id,session.project_id,session.workspace_id,session.connection_id,session.grant_id,session.native_session_id,session.revision,session.state]);
    const fingerprint=JSON.stringify([taskStamp(observedTask),sessionStamp(observed),text]);
    const key=messageKeys.current.get(fingerprint)??crypto.randomUUID();messageKeys.current.set(fingerprint,key);
    const feedback: SendFeedback = { taskId: observedTask.id, sessionId: observed.id, key, text, expectedRevision: observed.revision, committed: false };
    setSendFeedback(current => [...current.filter(message => message.key !== key), feedback]);
    let dispatched=false;
    try {
      const [task,session]=await Promise.all([api.taskGet(observedTask.id),sessionApi.sessionsGet(observed.id)]);
      const now=currentTask.current,nowSession=currentSessions.current.find(row=>row.id===observed.id);
      if (selectionGeneration.current.epoch!==selectionEpoch || !now || !nowSession || currentSessions.current.some(row=>row.task_id===observedTask.id&&uncertainCurrent.current.has(row.id)) || currentStatus.current!=='connected' || taskStamp(now)!==taskStamp(observedTask) || taskStamp(task)!==taskStamp(observedTask) || sessionStamp(nowSession)!==sessionStamp(observed) || sessionStamp(session)!==sessionStamp(observed) || session.task_id!==task.id || session.project_id!==task.project_id || !taskAllowsExecution(task) || session.state!=='ready') throw new Error(taskActionsMessages[language].changed);
      dispatched=true;
      const result=await sessionApi.sessionsSend(observed,text,key);
      if (!result || result.id!==observed.id || result.task_id!==observedTask.id || result.project_id!==observed.project_id || result.connection_id!==observed.connection_id || result.workspace_id!==observed.workspace_id || result.grant_id!==observed.grant_id || observed.native_session_id!==null&&result.native_session_id!==observed.native_session_id || !Number.isSafeInteger(result.revision) || result.revision<=observed.revision) throw new Error(taskActionsMessages[language].uncertain);
      messageKeys.current.delete(fingerprint);
      if (clearComposer) drafts.clearIfUnchanged(observedTask.id, text);
      setSendFeedback(current => current.map(message => message.key === key ? { ...message, committed: true } : message));
      setSessions(current => mergeProjections(current, [result]));
      setThreadRefresh(previous => ({ taskId: observedTask.id, version: (previous?.version ?? 0) + 1 }));
      try { await acknowledgeTaskMessage(result.id, key); }
      catch { await refresh(true); }
    } catch (e) {
      setSendFeedback(current => current.filter(message => message.key !== key));
      if (e instanceof DaemonError && e.code === 'TASK_MESSAGE_DISCARDED') messageKeys.current.delete(fingerprint);
      const unknown = dispatched && (!(e instanceof DaemonError) || e.code === 'OUTCOME_UNKNOWN' || !['none','not_started'].includes(e.sideEffectState));
      if (unknown) {
        setUncertainSessions(current => new Set([...current, observed.id]));
        void refresh(true);
      }
      if (selectionGeneration.current.epoch === selectionEpoch || dispatched) setSendError({ taskId: observedTask.id, text: errorText(e) });
    } finally {sendLock.current=false;changeSendBusy(false);}
  }
  function navigateTask(task:Task,action:TaskAction,opener:HTMLButtonElement) {
    if(busy||selected?.id!==task.id||selected.project_id!==task.project_id)return;
    setTaskIntent({taskId:task.id,projectId:task.project_id,action,key:crypto.randomUUID(),goalRun:action==='review'?runBrief?.target:undefined});
    if(action==='workspace')openPage('execution', opener);
    else {focusNextTab.current = true; changeTaskTab('details'); clearPages();}
  }
  async function cancelTask(task: Task) {
    if(!['draft','running','outcome_unknown'].includes(task.state))return;
    setBusy(true); setError('');
    const intent = cancelRequests.current.get(task.id) ?? { task, key: crypto.randomUUID() };
    cancelRequests.current.set(task.id, intent);
    try {
      await api.cancel(intent.task, intent.key);
      cancelRequests.current.delete(task.id);
      await refresh();
    } catch (error) {
      if (error instanceof DaemonError && ['none', 'not_started'].includes(error.sideEffectState)) {
        cancelRequests.current.delete(task.id);
      }
      showError(error);
    }
    finally { setBusy(false); }
  }
  async function loadEarlier() {
    setBusy(true);
    const request = ++eventReadSequence.current;
    setEventsFresh(false);
    try {
      const cursor = Math.max(0, earliestCursor - 100), batch = await api.events(cursor);
      if (request !== eventReadSequence.current) return;
      if (batch.gap) { setEventGapObserved(true); setError(t.eventGap); return; }
      const older = batch.events.filter(event => event.sequence <= earliestCursor);
      if (!older.length) { setEventGapObserved(true); setError(t.eventGap); return; }
      const window = earlierEventWindow(older, events);
      setEventSequence(batch.sequence);
      commitEvents(window.events); setWindowReplacement(window.reason); setByteLimitedPage(!!batch.byte_limited); setEarliestCursor(cursor); eventRequestCursor.current = cursor;
      setEventsFresh(true);
      if (window.replaced || batch.byte_limited) { setNextEventCursor(batch.next_cursor); setEventPageMore(batch.next_cursor < batch.sequence); }
    } catch (e) { showError(e); }
    finally { setBusy(false); }
  }
  async function loadNextEvents() {
    setBusy(true);
    const request = ++eventReadSequence.current;
    setEventsFresh(false);
    try {
      const cursor = nextEventCursor, batch = await api.events(cursor);
      if (request !== eventReadSequence.current) return;
      if (batch.gap || (batch.next_cursor <= cursor && batch.sequence > cursor)) { setEventGapObserved(true); setError(t.eventGap); return; }
      setEventSequence(batch.sequence);
      commitEvents(earlierEventWindow(batch.events, []).events); setWindowReplacement(null); setByteLimitedPage(!!batch.byte_limited); setEarliestCursor(cursor); setNextEventCursor(batch.next_cursor); setEventPageMore(batch.next_cursor < batch.sequence); eventRequestCursor.current = cursor;
      setEventsFresh(true);
    } catch (e) { showError(e); }
    finally { setBusy(false); }
  }
  async function loadMoreTasks() {
    if (!taskPageCursor || loadingTaskPage || refreshing || status !== 'connected') return;
    const request = refreshSequence.current;
    setLoadingTaskPage(true);
    try {
      const page = await api.tasksPage(taskPageCursor);
      if (request !== refreshSequence.current) return;
      if (snapshotSequence.current !== null && page.sequence < snapshotSequence.current) {
        await refresh(true);
        return;
      }
      loadedOlderTasks.current = true;
      setTaskPageCursor(page.next_cursor);
      setTasks(current => {
        const known = new Set(current.map(task => task.id));
        return [...current, ...page.tasks.filter(task => !known.has(task.id))];
      });
    } catch (error) { showError(error); }
    finally { setLoadingTaskPage(false); }
  }
  const openTask = useCallback((id: string) => {
    if (!selectionGeneration.current.id && view === 'tasks' && !page) workspaceScroll.current = scrollRef.current?.scrollTop ?? 0;
    tabScroll.current.clear(); restoreTab.current = null;
    releaseHistoryPage();
    setSelectedId(id); setTaskOpenRequest(request => request + 1);
    setTab('conversation'); setView('tasks'); clearPages(); createKey.current = null;
    if (latestTaskIds.current.has(id) || status !== 'connected') return;
    const seen = snapshotSequence.current;
    void api.taskGet(id).then(task => {
      if (task.id !== id || (seen !== null && snapshotSequence.current !== null && snapshotSequence.current < seen)) return;
      setTasks(current => {
        const existing = current.find(row => row.id === id);
        if (!existing) return [...current, task];
        return existing.revision < task.revision ? current.map(row => row.id === id ? task : row) : current;
      });
    }).catch(error => { if (selectionGeneration.current.id === id) setError(error instanceof Error ? error.message : String(error)); });
  }, [view, page, clearPages, scrollRef, status, releaseHistoryPage]);
  function viewNotificationEvent(eventId: string) { setFocusedEventId(eventId); setFocusedEventRequest(current => current + 1); setView('history'); setSelectedId(undefined); clearPages(); }
  function navigate(next: View) {
    if (page && next === view) {
      backToBase();
      return;
    }
    if (next !== 'history') releaseHistoryPage();
    setView(next); clearPages(); setSelectedId(undefined); createKey.current = null;
  }
  const filtered = tasks.filter(task => {
    const state = observedState(task);
    return (!projectId || task.project_id === projectId) && (filter === 'all'
      || (filter === 'active' ? activeStates.has(state) : filter === 'attention' ? attentionStates.has(state) : filter === 'drafts' ? state === 'draft' : finishedStates.has(state)));
  });
  const taskEvents = selected ? events.filter(event => event.aggregate_id === selected.id || selectedSessions.some(session => session.id === event.aggregate_id)) : [];
  const recoveredForTask = recoveredMessages.filter(receipt => receipt.task_id === selected?.id);
  const pendingForTask = pendingMessages.filter(pending => selectedSessions.some(session => session.id === pending.session_id));
  async function discardSavedMessage(pending: PendingTaskMessage) {
    setBusy(true);
    setError('');
    try {
      const result = await resolveTaskMessage(pending);
      if (result === 'discarded') {
        for (const [fingerprint, key] of messageKeys.current) {
          if (key === pending.request_key) messageKeys.current.delete(fingerprint);
        }
      }
      setConfirmDiscard(undefined);
      await refresh(true);
    } catch (error) {
      showError(error);
    } finally {
      setBusy(false);
    }
  }
  function taskBySessionLabel(pending: PendingTaskMessage) {
    const recordedSession = sessions.find(session => session.id === pending.session_id);
    return tasks.find(task => task.id === recordedSession?.task_id)?.goal ?? pending.session_id;
  }
  function messageResolutionControls(pending: PendingTaskMessage) {
    return confirmDiscard === pending.request_key
      ? <div key={pending.request_key}>
        <p>{language === 'zh' ? '若消息已提交，将显示原回执。否则会放弃这条待发送消息。' : 'If the message was committed, AgentBaton will show its receipt. Otherwise it will discard the pending send.'}</p>
        <button type="button" disabled={busy || status !== 'connected'} onClick={() => void discardSavedMessage(pending)}>{language === 'zh' ? '确认核对并放弃' : 'Confirm check and discard'}</button>
        <button type="button" disabled={busy} onClick={() => setConfirmDiscard(undefined)}>{c.close}</button>
      </div>
      : <button type="button" key={pending.request_key} disabled={busy || status !== 'connected'} onClick={() => setConfirmDiscard(pending.request_key)}>{language === 'zh' ? '核对或放弃待发送消息' : 'Check or discard pending message'}</button>;
  }
  const recoveryLabels = language === 'zh'
    ? { received: '已找回任务消息回执', acknowledge: '确认已查看', review: '请确认已查看找回的回执，再发送下一条消息。', pending: '有任务消息等待核对回执。刷新可重新查询。', unavailable: '任务消息回执暂不可用。请刷新后再发送。' }
    : { received: 'Task message receipt recovered', acknowledge: 'Mark as seen', review: 'Mark the recovered receipt as seen before sending another message.', pending: 'A task message is awaiting its receipt. Refresh to check again.', unavailable: 'Task message recovery is unavailable. Refresh before sending.' };
  async function markMessageSeen(receipt: TaskMessageReceipt) {
    try {
      await acknowledgeTaskMessage(receipt.session_id, receipt.request_key);
      setRecoveredMessages(current => current.filter(row => row.session_id !== receipt.session_id || row.request_key !== receipt.request_key));
      drafts.clearIfUnchanged(receipt.task_id, receipt.text);
      setSendError(current => current?.taskId === receipt.task_id ? undefined : current);
      await refresh(true);
    } catch (failure) {
      showError(failure);
    }
  }
  const showingCanvas = view === 'tasks';
  const nav: [Exclude<View, 'quick'>, IconName, string][] = [['tasks', 'grid', t.tasks], ['capabilities', 'capabilities', t.capabilities], ['history', 'history', t.history]];
  const projectName = (id: string | undefined) => (id ? projectById.get(id)?.name : undefined) ?? t.localDrafts;
  const intentTask=taskIntent&&selectedId===taskIntent.taskId?tasks.find(task=>task.id===taskIntent.taskId&&task.project_id===taskIntent.projectId):undefined;
  const pageTitles: Record<InlinePage, string> = {
    standalone: standaloneConversationMessages[language].title, projects: c.projectSettings,
    execution: c.execution, search: c.searchTasks, conversion: c.convertTitle, settings: c.settings,
  };
  const matches = query.trim() ? tasks.filter(task => task.goal.toLocaleLowerCase().includes(query.trim().toLocaleLowerCase())) : tasks;
  const eventPager = <>{eventGapObserved && <p role="status">{language === 'zh' ? '事件历史有缺口。刷新可重新读取最近一页。' : 'Event history has a gap. Refresh to reload the recent page.'}</p>}{windowReplacement && <p role="status">{windowReplacement === 'bytes' ? t.windowBudget : t.windowLimit}</p>}{byteLimitedPage && <p role="status">{t.bytePageLimit}</p>}{eventPageMore && <div className="event-page-controls"><p className="hint">{t.eventPageMore}</p><Button onClick={() => void loadNextEvents()} disabled={busy || status !== 'connected'}>{t.nextEvents}</Button></div>}</>;
  return <AppShell className="shell" navbar={{ width: { base: 50, xs: 76 }, breakpoint: 0 }} padding={0}>
    <AppShell.Navbar component="aside" className="sidebar">
      <div className="sidebar-top">
        <Button className="new-button" aria-label={c.newTask} title={c.newTask} aria-keyshortcuts="Meta+N Control+N" onClick={newTask}><Icon name="plus" /></Button>
        <Button className="nav-item" aria-label={c.search} title={c.search} aria-keyshortcuts="Meta+K Control+K" aria-current={page === 'search' ? 'page' : undefined} onClick={event => { setQuery(''); openPage('search', event.currentTarget); }}><Icon name="search" /></Button>
      </div>
      <nav aria-label={language === 'zh' ? '主导航' : 'Main navigation'}>
        {nav.map(([item, icon, label]) => <Button className="nav-item" key={item} aria-label={label} aria-current={!page && view === item ? 'page' : undefined} onClick={() => navigate(item)} title={label}><Icon name={icon} /></Button>)}
        <Button className="nav-item" aria-label={c.quick} title={c.quick} aria-current={view === 'quick' && !page ? 'page' : undefined} onClick={() => navigate('quick')}><Icon name="chat" /></Button>
      </nav>
      <div className="sidebar-bottom">
        <TaskNotifications tasks={taskSnapshotLimited ? tasks.filter(task => latestTaskIds.current.has(task.id)) : tasks} sessions={sessions} events={events} language={language} observation={{ connected: status === 'connected', tasksFresh, sessionsFresh, eventsFresh, eventSequence, eventLimited: taskSnapshotLimited || eventGapObserved || earliestCursor > 0 || eventPageMore || byteLimitedPage || windowReplacement !== null }} onOpenTask={openTask} onViewEvent={viewNotificationEvent} />
        <div className="sidebar-refresh">
          <Button type="button" className="nav-item" aria-label={t.refresh} aria-describedby="connection-status"
            title={t.refresh + ' · ' + t[status]} disabled={busy} onClick={() => void refresh()}><Icon name="refresh" /></Button>
          <span role="status" id="connection-status" className={'connection ' + status}>
            <span className="status-dot" aria-hidden="true" /><span className="sr-only">{status === 'disconnected' ? c.offline : t[status]}</span>
          </span>
        </div>
        <Button className="nav-item" aria-label={c.projectSettings} title={projectId ? c.projectSettings + ' · ' + projectName(projectId) : c.projectSettings} aria-current={page === 'projects' ? 'page' : undefined} onClick={event => openPage('projects', event.currentTarget, !selected)}><Icon name="folder" /></Button>
        <Button className="nav-item" data-testid="settings-nav" aria-label={c.settings} title={c.settings} aria-current={page === 'settings' ? 'page' : undefined} onClick={event => { setSettingsSection('general'); openPage('settings', event.currentTarget, true); }}><Icon name="settings" /></Button>
      </div>
    </AppShell.Navbar>
    <AppShell.Main className="main"><div ref={scrollRef} tabIndex={-1} className="page-scroll"><div className="canvas">
      {status === 'disconnected' ? <section className="disconnected-panel">
        <Button type="button" className="primary" onClick={() => void refresh()}>{t.reconnect}</Button>
        {tasks.length > 0 && <span>{c.cachedTasks}</span>}
        {error && <Disclosure><DisclosureLabel>{c.connectedHelp}</DisclosureLabel><Code block>{error}</Code></Disclosure>}
      </section> : error && <Alert className="error" role="alert" color="red" title={t.error}>{error}</Alert>}
      <div className="inline-base" hidden={page !== null}>
      <RecoveryBanner language={language} controller={recovery} onOpen={opener => { setSettingsSection('recovery'); openPage('settings', opener); }} />
      {messageRecoveryUnavailable && <p role="status">{recoveryLabels.unavailable}</p>}
      {!selected && uncertainSessions.size > recoveredMessages.length && <p role="status">{recoveryLabels.pending}</p>}
      {pendingMessages.filter(pending => !selected || !sessions.some(session => session.id === pending.session_id)).map(pending => (
        <div key={pending.request_key} className="task-next">
          <p>{taskBySessionLabel(pending)}</p>{messageResolutionControls(pending)}
        </div>
      ))}
      {!selected && recoveredMessages.map(receipt => (
        <p key={receipt.turn_id} role="status">
          <Button type="button" onClick={() => openTask(receipt.task_id)}>{recoveryLabels.received}</Button>
        </p>
      ))}
      {showingCanvas && !selected && <>
        <header className="page-heading"><Title order={1}>{projectId ? projectName(projectId) : t.tasks}</Title></header>
        {(tasks.length > 0 || status === 'connected') && <div className="filter-row" aria-label={c.filters}>
          {(['all', 'active', 'attention', 'drafts', 'done'] as const).map(item =>
            <Button key={item} aria-pressed={filter === item} onClick={() => setFilter(item)}>{c[item]}</Button>)}
        </div>}
        {filtered.length > 0 ? <div className="task-grid">{filtered.map(task => {
          const session = sessionByTask.get(task.id);
          const state = observedState(task);
          const agent = session ? connectionById.get(session.connection_id)?.name : undefined;
          return <TaskCard key={task.id} id={task.id} title={task.goal} state={state} stateLabel={stateText(state)}
            progress={taskCardProgress(state, session, taskActivity.get(task.id), language)}
            agent={agent} project={projectById.get(task.project_id ?? '')?.name} openLabel={c.openTask} onOpen={openTask} />;
        })}</div> : status === 'connected' && <p className="canvas-empty">
          {filter === 'all' ? projectId ? c.emptyProject : c.emptyTasks : c.noMatches}
          {filter !== 'all' && <Button type="button" className="text-button" onClick={() => setFilter('all')}>{c.clearFilters}</Button>}
        </p>}
        {tasks.some(task => !latestTaskIds.current.has(task.id)) && <p className="hint">{language === 'zh' ? '较早任务显示上次读取的状态。打开任务可立即刷新。' : 'Earlier tasks show their last read status. Open a task to refresh it.'}</p>}
        {taskPageCursor && <Button className="text-button" type="button" disabled={refreshing || loadingTaskPage || status !== 'connected'} onClick={() => void loadMoreTasks()}>{language === 'zh' ? '加载更早的任务' : 'Load earlier tasks'}</Button>}
      </>}
      {showingCanvas && selected && <section className="task-thread" key={selected.id} data-testid="task-thread" data-task-id={selected.id}><header className="page-heading">
        <div className="page-title"><Button type="button" className="icon-button" aria-label={c.back} title={c.back} onClick={closeTask}><Icon name="back" /></Button><Title order={1} ref={taskTitle} tabIndex={-1}>{selected.goal}</Title></div>
        <span className={`task-state state-${taskPhase}`}><span className="status-dot" />{stateText(taskPhase ?? selected.state)}</span>
      </header>
      <Tabs value={tab} keepMountedMode="display-none" onChange={value => {
        if (value !== 'conversation' && value !== 'artifacts' && value !== 'details') return;
        changeTaskTab(value);
      }}>
        <Tabs.List className="thread-tabs" aria-label={language === 'zh' ? '任务内容' : 'Task content'}>
          {(['conversation', 'artifacts', 'details'] as const).map(item => <Tabs.Tab key={item} value={item}
            id={'tab-' + item} aria-controls={'panel-' + item}>{c[item]}</Tabs.Tab>)}
        </Tabs.List>
        <Tabs.Panel value="conversation" id="panel-conversation" aria-labelledby="tab-conversation">
        <>
          {sendError?.taskId === selected.id && <Alert className="error" role="alert" color="red" title={t.error}>{sendError.text}</Alert>}
          {selected.state === 'draft' && !selectedSessions.length ? <Button className="primary" disabled={busy || status !== 'connected'} onClick={event => navigateTask(selected, 'workspace', event.currentTarget)}>{c.configure}</Button> : <>
            {taskPhase === 'awaiting_acceptance' || taskPhase === 'awaiting_approval' ? <div className="task-next">
              <div><p>{runBrief?.expired ? c.reviewExpired : c.reviewReason}</p>
                {!!runBrief?.artifacts?.length && <ul className="task-artifacts-brief">{runBrief.artifacts.map(path => <li key={path}><code>{path}</code></li>)}</ul>}
              </div><Button className="primary" onClick={event => navigateTask(selected, 'review', event.currentTarget)}>{c.review}</Button>
            </div> : taskPhase === 'blocked' ? <div className="task-next">
              <p>{runBrief?.blocker ?? c.blockedReason}</p><Button onClick={event => navigateTask(selected, 'review', event.currentTarget)}>{c.viewEvidence}</Button>
            </div> : needsRecovery ? <div className="task-next">
              <p>{recoveredForTask.length ? recoveryLabels.review : recentSession?.last_error === 'daemon_restart_requires_reconciliation' ? c.taskRestartUnknown : c.taskSessionUnknown}</p>
              <Button type="button" onClick={event => {
                void refresh(true);
                if (sessionDetails.current) {
                  sessionDetails.current.open = true;
                  sessionDetails.current.querySelector('summary')?.focus();
                } else if (selected.project_id) navigateTask(selected, 'review', event.currentTarget);
              }}>{c.reconcile}</Button>
            </div> : null}
            {pendingForTask.map(messageResolutionControls)}
            {selectedConnection && <p className="thread-agent">{selectedConnection.name}</p>}
            <TaskTranscript key={journalGeneration} task={selected} language={language} connected={status === 'connected'} observing={tab === 'conversation' && !page}
              generation={threadRefresh?.taskId === selected.id ? threadRefresh.version : 0}
              feedback={sendFeedback.filter(message => message.taskId === selected.id)} recovered={recoveredForTask}
              receiptLabel={recoveryLabels.received} acknowledgeLabel={recoveryLabels.acknowledge}
              onAcknowledge={receipt => void markMessageSeen(receipt)} onObserved={observedMessages} evidenceRef={sessionDetails}
              evidence={selectedSessions.length ? <>
                {selectedSessions.map(session => <p key={session.id}>{recordedSessionState(session, language)} · <code>{session.id}</code>{session.last_error && <span> · {session.last_error}</span>}</p>)}
                <EventList events={taskEvents} empty={t.noEvents} language={language} taskName={() => selected.goal} />
                <Button className="text-button" onClick={() => navigate('history')}>{t.history}</Button>
              </> : null} />
            {(selectedSessions.length > 0 || selected.state !== 'draft') && <Disclosure className="secondary-section">
              <DisclosureLabel>{c.taskActions}</DisclosureLabel>
              <TaskActions task={selected} language={language} busy={busy} sendBusy={sendBusy} connected={status==='connected'} canSend={canCompose} recipient={readySession ? `${selectedConnection?.name ?? readySession.connection_id} · ${readySession.id}` : undefined} multipleSessions={readySessions.length>1} uncertain={needsRecovery} onNavigate={navigateTask} onSend={task=>void sendTaskText(task,task.goal)} />
            </Disclosure>}
          </>}
        </>
        </Tabs.Panel>
        <Tabs.Panel value="artifacts" id="panel-artifacts" aria-labelledby="tab-artifacts">
        {tab === 'artifacts' && <>
          <ArtifactValidation key={selected.id} task={selected} sessions={sessions} language={language} connected={status === 'connected'} />
          <Disclosure className="secondary-section"><DisclosureLabel>{c.advancedValidation}</DisclosureLabel>
            <DataContractValidation key={`data-${selected.id}`} task={selected} sessions={sessions} language={language} connected={status === 'connected'} />
            <CommandValidation key={`command-${selected.id}`} task={selected} sessions={sessions} language={language} connected={status === 'connected'} />
          </Disclosure>
          {selected.state === 'accepted' && status === 'connected' && <TaskExperienceProposal task={selected} language={language} project={projectById.get(selected.project_id ?? '')} selectedProjectId={projectId} />}
        </>}
        </Tabs.Panel>
        <Tabs.Panel value="details" id="panel-details" aria-labelledby="tab-details">
        {(tab === 'details'||detailsTaskId===selected.id) && <div className="task-details" hidden={tab!=='details'}>
          <div className="task-facts"><span>{projectName(selected.project_id)}</span>{selectedConnection && <span>{selectedConnection.name}</span>}</div>
          {taskIntent?.action !== 'review' && <TaskCodeWorkspace key={`code-workspace-${selected.id}`} task={selected} language={language} connected={status === 'connected'} />}
          <GoalPlanning key={`goal-${selected.id}`} navigation={intentTask?.id===selected.id&&taskIntent?.action!=='workspace'?{target:taskIntent!.action==='review'?'execution':'plan',requestId:taskIntent!.key, goalRun:taskIntent!.goalRun}:undefined} task={selected} language={language} connected={status === 'connected'} />
          {taskIntent?.action === 'review' && <TaskCodeWorkspace key={`review-workspace-${selected.id}`} task={selected} language={language} connected={status === 'connected'} />}
          <TaskPlanSummary key={selected.id} task={selected} language={language} connected={status === 'connected'} />
          {selected.project_id && <Disclosure className="secondary-section"><DisclosureLabel>{c.deliveryTools}</DisclosureLabel>
            <TaskIntegration key={`integration-${selected.id}`} task={selected} language={language} connected={status === 'connected'} />
            <FactoryRuntime key={`factory-${selected.id}`} task={selected} language={language} connected={status === 'connected'} />
          </Disclosure>}
          {['draft','running','outcome_unknown'].includes(selected.state) && <Button disabled={busy || status !== 'connected'} title={t.cancelHelp} onClick={() => void cancelTask(selected)}>{t.cancel}</Button>}
          <Disclosure className="secondary-section"><DisclosureLabel>{c.advancedDetails}</DisclosureLabel>
            <dl><dt>{t.taskId}</dt><dd><code>{selected.id}</code></dd><dt>{t.revision}</dt><dd>{selected.revision}</dd><dt>{c.sessionState}</dt><dd><code>{selected.state}</code></dd><dt>{t.updated}</dt><dd>{selected.updated_at}</dd></dl>
          </Disclosure>
        </div>}
        </Tabs.Panel>
      </Tabs></section>}
      {view === 'capabilities' && <CapabilitiesPage language={language} connected={status === 'connected'}
        projects={projects} projectId={projectId} sessions={sessions} sessionsFresh={sessionsFresh} refreshScope={() => void refresh(true)} />}
      {view === 'history' && <>
        <div className="page-heading"><Title order={1}>{t.history}</Title></div>
        <EventList events={events} language={language} filterable empty={t.noEvents} focusedEventId={focusedEventId} focusRequest={focusedEventRequest}
          taskName={id => tasks.find(task => task.id === id || sessions.some(session => session.id === id && session.task_id === task.id))?.goal} />
        {eventPager}
        {earliestCursor > 0 && <Button onClick={() => void loadEarlier()} disabled={busy || status !== 'connected'}>{t.earlier}</Button>}
      </>}
      {view === 'quick' && <><header className="page-heading"><Title order={1}>{c.quick}</Title><Button type="button" disabled={busy} onClick={event => openPage('standalone', event.currentTarget)}>{standaloneConversationMessages[language].entry}</Button></header><QuickConversation language={language} connected={status === 'connected'} busy={busy||sendBusy||messageRecoveryUnavailable} tasks={tasks} sessions={sessions} connections={connections} uncertainSessions={uncertainSessions} onUncertain={id=>setUncertainSessions(current=>new Set([...current,id]))} onBusy={changeSendBusy} refresh={()=>refresh(true)} summary={quickSummary} summaryProject={quickSummaryProject} onSummary={(text,sourceProject)=>{setQuickSummary(text);if(sourceProject!==undefined)setQuickSummaryProject(sourceProject);}} onConvert={(summary,sourceProject,opener)=>{ const targetProject=sourceProject === undefined ? projectId : sourceProject === 'local' ? '' : sourceProject; setConversionProject(targetProject); setConversionSource(sourceProject); setConversionSummary(summary); createKey.current=null; openPage('conversion', opener); }} /></>}
      </div>
      {pageVisits.map(visit => <section key={visit.page} className="inline-page" data-page={visit.page} hidden={page !== visit.page}
        aria-labelledby={`inline-title-${visit.page}`}>
        <header className="page-heading">
          <div className="page-title">
            {visit.showBack && <Button type="button" className="icon-button" aria-label={c.backPage} title={c.backPage} onClick={backPage}><Icon name="back" /></Button>}
            <Title order={1} id={`inline-title-${visit.page}`} tabIndex={-1}>{pageTitles[visit.page]}</Title>
          </div>
          {visit.page === 'projects' && projectId && <Button type="button" onClick={() => { setProjectId(''); createKey.current = null; }}>{c.allProjects}</Button>}
        </header>
        <div className="inline-page-content">
          {visit.page === 'projects' && <Projects projects={projects} selectedId={projectId} onSelect={id => { setProjectId(id); createKey.current = null; }} refresh={refresh} connected={status === 'connected'} language={language} />}
          {visit.page === 'standalone' && <StandaloneConversations language={language} embedded connected={status==='connected'} onBusy={setBusy} onConvert={(summary,sourceProject,opener)=>{setConversionProject(sourceProject==='local'?'':sourceProject);setConversionSource(sourceProject);setConversionSummary(summary);createKey.current=null;openPage('conversion', opener);}} />}
          {visit.page === 'execution' && (taskIntent?.action==='workspace'&&!intentTask?<p>{taskActionsMessages[language].missing}</p>:<ManagedSessions embedded fixedTaskContext={taskIntent?.action === 'workspace' && !!intentTask?.project_id && intentTask.project_id !== 'local'} sharedSendBusy={sendBusy||messageRecoveryUnavailable} onSendBusyChange={changeSendBusy} uncertainSessions={uncertainSessions} onUncertain={id=>setUncertainSessions(current=>new Set([...current,id]))} key={taskIntent?.action==='workspace'?taskIntent.taskId:'execution'} initialTaskId={taskIntent?.action==='workspace'?intentTask?.id:selected?.id} language={language} connected={status === 'connected'} projects={projects} tasks={taskIntent?.action==='workspace'&&intentTask?[intentTask]:tasks} projectId={taskIntent?.action==='workspace'?intentTask?.project_id??'':selected?.project_id ?? projectId} onProjectChange={id => { setProjectId(id); createKey.current = null; }} refreshTasks={refresh} />)}
          {visit.page === 'settings' && <SettingsPanel key={settingsSection} language={language} onLanguage={setLanguage} status={status}
            initialSection={settingsSection} recovery={recovery} hostRegistration={hostRegistration} />}
      {visit.page === 'search' && <>
        <label className="sr-only" htmlFor="task-search">{c.searchTasks}</label>
        <Input id="task-search" value={query} onChange={event => setQuery(event.target.value)} placeholder={c.searchPlaceholder} data-page-autofocus onKeyDown={event => {
          if (event.key === 'Enter' && !event.nativeEvent.isComposing && matches[0]) { event.preventDefault(); openTask(matches[0].id); }
        }} />
        {matches.length ? <ul className="search-results">{matches.map(task => <li key={task.id}>
          <Button className="record-button" onClick={() => openTask(task.id)} title={task.goal}><span>{task.goal}</span><small>{projectName(task.project_id)}</small><span className="task-state">{stateText(observedState(task))}</span></Button>
        </li>)}</ul> : <p>{c.noMatches}</p>}
      </>}
      {visit.page === 'conversion' && <><label htmlFor="conversion-summary">{c.summary}</label><Textarea id="conversion-summary" rows={5} value={conversionSummary} maxLength={8192} onChange={event => { setConversionSummary(event.target.value); createKey.current = null; }} /><label>{t.project}<Select value={conversionProject ?? ''} onChange={value => { setConversionProject(value); createKey.current = null; }}>
        <SelectOption value="">{t.localDrafts}</SelectOption>{projects.filter(project => !project.archived || project.id === conversionProject).map(project => <SelectOption key={project.id} value={project.id} disabled={project.archived}>{project.name}</SelectOption>)}
      </Select></label>
      {conversionSource !== undefined && (conversionSource === 'local' ? '' : conversionSource) !== conversionProject &&
        <p>{c.convertSource} · {projectName(conversionSource)}. {c.convertCrossProject}</p>}
      <Button className="primary" disabled={busy || status !== 'connected' || !conversionSummary.trim() || !!projectById.get(conversionProject ?? '')?.archived} onClick={() => void createTask(conversionSummary, true, conversionProject)}>{c.createDraft}</Button></>}
        </div>
      </section>)}
    </div></div>
    {showingCanvas && (!selected ? status === 'connected' : tab === 'conversation' && (canCompose || threadRefresh?.taskId === selected.id && taskAllowsExecution(selected) && !needsRecovery || !!drafts.read(selected.id))) &&
      <TaskComposer taskId={selected?.id} recipient={selectedConnection?.name} language={language} drafts={drafts} inputRef={composer}
        hidden={page !== null} busy={busy || sendBusy} readOnly={!!selected && (!canCompose || status !== 'connected')}
        lockedReason={selected && (status !== 'connected' ? c.offline : recoveredForTask.length ? recoveryLabels.review : uncertainTaskSend ? c.unsent : undefined)}
        projects={projects} projectId={projectId} onProject={id => { setProjectId(id); createKey.current = null; }}
        onEditGoal={() => { createKey.current = null; }}
        onSubmit={text => { if (selected) void sendTaskText(selected, text, true); else void createTask(text); }} />}
    </AppShell.Main>
  </AppShell>;
}
const eventLabels: Record<string, [string, string]> = {
  'task.created': ['Task created', '已创建任务'],
  'task.cancel_requested': ['Stop requested', '已请求停止'],
  'task.cancelled': ['Stop confirmed', '已确认停止'],
  'task.accepted': ['Result accepted', '结果已验收'],
  'project.imported': ['Project imported', '已导入项目'],
  'approval.confirmed': ['Approval recorded', '已记录审批'],
  'session.message_queued': ['Message queued', '消息已入队'],
  'conversation.message_queued': ['Message queued', '消息已入队'],
  'session.update': ['Agent activity', 'Agent 活动'],
  'conversation.update': ['Agent activity', 'Agent 活动'],
  'session.turn_ended': ['Turn ended', '回合已结束'],
};
function EventList({ events, empty, language, taskName, focusedEventId, focusRequest = 0, filterable = false }: {
  events: JournalEvent[]; empty: string; language: Language; taskName: (id: string) => string | undefined;
  focusedEventId?: string; focusRequest?: number; filterable?: boolean;
}) {
  const list = useRef<HTMLUListElement>(null);
  const [filter, setFilter] = useState<'all' | 'tasks' | 'messages' | 'approvals'>('all');
  useEffect(() => {
    if (focusedEventId) setFilter('all');
  }, [focusedEventId, focusRequest]);
  const lastFocusRequest = useRef<number>(0);
  useEffect(() => {
    if (!focusedEventId || lastFocusRequest.current === focusRequest) return;
    const entry = document.getElementById(`journal-event-${focusedEventId}`);
    if (!entry || !list.current?.contains(entry)) return;
    lastFocusRequest.current = focusRequest;
    const disclosure = entry.closest('details');
    if (disclosure) disclosure.open = true;
    entry.scrollIntoView?.({ block: 'nearest' });
  }, [focusedEventId, focusRequest, events, filter]);
  const zh = language === 'zh';
  const time = new Intl.DateTimeFormat(language, { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' });
  const groups: JournalEvent[][] = [];
  for (const event of events) {
    if (filter === 'tasks' && !event.kind.startsWith('task.')
      || filter === 'messages' && !/^(session|conversation)\./.test(event.kind)
      || filter === 'approvals' && !/^(approval|execution_grant)\./.test(event.kind)) continue;
    const previous = groups.at(-1);
    if (event.kind.endsWith('.update') && previous?.[0].kind === event.kind && previous[0].aggregate_id === event.aggregate_id) previous.push(event);
    else groups.push([event]);
  }
  const labels = canvasMessages[language].journalFilters;
  return <section className="events">
    {filterable && events.length > 0 && <label>{labels.label} <select value={filter} onChange={event => setFilter(event.target.value as typeof filter)}>
      {(['all', 'tasks', 'messages', 'approvals'] as const).map(kind => <option key={kind} value={kind}>{labels[kind]}</option>)}
    </select></label>}
    {groups.length ? <ul ref={list} className="journal-list">{groups.reverse().map(group => {
    const event = group.at(-1)!;
    const label = eventLabels[event.kind]?.[zh ? 1 : 0] ?? (zh ? '已记录事件' : 'Recorded event');
    const date = new Date(event.occurred_at);
    const name = taskName(event.aggregate_id);
    return <li key={event.event_id}><details><summary>
      <span>{label}{group.length > 1 ? ` ×${group.length}` : ''}</span>{name && <span className="journal-object">{name}</span>}
      <time dateTime={event.occurred_at}>{Number.isNaN(+date) ? '—' : time.format(date)}</time>
    </summary>{group.map(entry => <section id={`journal-event-${entry.event_id}`} key={entry.event_id}>
      <p><code>{entry.kind}</code> <code>#{entry.sequence}</code> <time>{entry.occurred_at}</time></p><pre>{JSON.stringify(entry, null, 2)}</pre>
    </section>)}</details></li>;
  })}</ul> : <p>{filter === 'all' ? empty : labels.empty}</p>}</section>;
}
