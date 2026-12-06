import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { api, DaemonError, acknowledgeTaskMessage, taskAllowsExecution, taskHasAcceptanceProjection, type JournalEvent, type Task, type Project, type TaskMessageReceipt } from './api';
import { initialLanguage, messages, type Language } from './i18n';
import { canvasMessages } from './canvas-i18n';
import { Projects } from './Projects';
import { TaskCodeWorkspace } from './TaskCodeWorkspace';
import { TaskExperienceProposal } from './TaskExperienceProposal';
import { Connections } from './Connections';
import { ManagedSkills } from './ManagedSkills';
import { ManagedMcps } from './ManagedMcps';
import { ManagedSessions, sessionEventText } from './ManagedSessions';
import { sessionApi, type ManagedSession, type NamedConnection } from './session-api';
import { sessionMessages } from './session-i18n';
import { ContextDialog } from './ContextDialog';
import { Hosts, useHostRegistrationSession } from './Hosts';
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
import { Icon } from './Icons';
import { earlierEventWindow, type WindowReplacement } from './event-window';
import { TaskNotifications } from './TaskNotifications';
import { groupTranscript, taskMessageText, useTaskThreadHistory } from './task-thread-history';
import { goalGraphApi } from './goal-graph-api';
import { graphDetailsShape, graphSummaryMeetsFloor, graphSummaryShape } from './goal-graph-guards';
import { goalExecutionApi, goalRunShape } from './goal-execution-api';
import { goalApi } from './goal-api';
import { WorkspaceAppearance, WorkspaceDock, WorkspaceMeter, type WorkspacePanel } from './Workspace';
import { initialWorkspaceTheme, storeWorkspaceTheme, type WorkspaceTheme } from './workspace-themes';

type View = 'work' | 'quick';
type Filter = 'all' | 'active' | 'attention' | 'drafts' | 'done';
type Tab = 'conversation' | 'artifacts' | 'details';
type JournalFilter = 'all' | 'tasks' | 'messages' | 'approvals' | 'capabilities';
type GoalRunTarget = { scopeId: string; runId: string; graph: boolean };
type Dialog = 'create' | 'projects' | 'execution' | 'search' | 'conversion' | 'standalone' | null;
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
  const [theme, setTheme] = useState(initialWorkspaceTheme);
  useLayoutEffect(() => {
    document.documentElement.dataset.workspaceTheme = theme;
  }, [theme]);
  function selectTheme(theme: WorkspaceTheme) {
    setTheme(theme);
    storeWorkspaceTheme(theme);
  }
  const t = messages[language], c = canvasMessages[language];
  const [view, setView] = useState<View>('work');
  const [dialog, setDialog] = useState<Dialog>(null);
  const [historyFilter, setHistoryFilter] = useState<JournalFilter>('all');
  const [panel, setWorkspacePanel] = useState<WorkspacePanel | null>(null);
  const panelOpener = useRef<HTMLElement | null>(null);
  const workspaceCopy = language === 'zh'
    ? { workspace: '任务工作区', tools: '工作区工具', settings: '配置', loading: '正在读取历史…', historyError: '无法读取最新历史。', categories: '能力类别', sections: '配置类别' }
    : { workspace: 'Task workspace', tools: 'Workspace tools', settings: 'Configuration', loading: 'Loading history…', historyError: 'Could not load the latest history.', categories: 'Capability category', sections: 'Configuration section' };
  const [capability, setCapability] = useState<'connections' | 'skills' | 'mcp'>('connections');
  const [settingsSection, setSettingsSection] = useState<'general' | 'hosts'>('general');
  const hostRegistration = useHostRegistrationSession();
  const [taskIntent,setTaskIntent] = useState<{taskId:string;projectId:string|undefined;action:TaskAction;key:string;guided?:boolean;goalRun?:GoalRunTarget}|null>(null);
  const [detailsTaskId,setDetailsTaskId]=useState<string>();
  const [filter, setFilter] = useState<Filter>('all');
  const [tab, setTab] = useState<Tab>('conversation');
  const [query, setQuery] = useState('');
  const [tasks, setTasks] = useState<Task[]>([]);
  const [projects, setProjects] = useState<Project[]>([]);
  const [connections, setConnections] = useState<NamedConnection[]>([]);
  const [sessions, setSessions] = useState<ManagedSession[]>([]);
  const [projectId, setProjectId] = useState('');
  const [events, setEvents] = useState<JournalEvent[]>([]);
  const [earliestCursor, setEarliestCursor] = useState(0);
  const [nextEventCursor, setNextEventCursor] = useState(0);
  const [eventPageMore, setEventPageMore] = useState(false);
  const [windowReplacement, setWindowReplacement] = useState<WindowReplacement>(null);
  const [byteLimitedPage, setByteLimitedPage] = useState(false);
  const [tasksFresh, setTasksFresh] = useState(false);
  const [sessionsFresh, setSessionsFresh] = useState(false);
  const [eventsFresh, setEventsFresh] = useState(false);
  const [eventRead, setEventRead] = useState<'loading' | 'ready' | 'error'>('loading');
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
  const [goal, setGoal] = useState('');
  const [creation, setCreation] = useState<{ goal: string; projectId: string } | null>(null);
  const [creationError, setCreationError] = useState('');
  const [quickSummary, setQuickSummary] = useState('');
  const [quickSummaryProject,setQuickSummaryProject] = useState<string|undefined>(undefined);
  const [conversionSummary, setConversionSummary] = useState('');
  const [conversionProject,setConversionProject] = useState<string|undefined>(undefined);
  const [conversionSource,setConversionSource] = useState<string>();
  const [recoveredMessages, setRecoveredMessages] = useState<TaskMessageReceipt[]>([]);
  const [messageRecoveryUnavailable, setMessageRecoveryUnavailable] = useState(false);
  const [uncertainSessions, setUncertainSessions] = useState<Set<string>>(() => new Set());
  const createInFlight = useRef(false);
  const createKeys = useRef(new Map<string, string>());
  const messageKeys = useRef(new Map<string, string>());
  const refreshSequence = useRef(0);
  const pageScroll = useRef<HTMLDivElement>(null);
  const taskHeading = useRef<HTMLHeadingElement>(null);
  const desktopScroll = useRef(0);
  const taskOrigin = useRef<string | null>(null);
  useLayoutEffect(() => {
    if (!pageScroll.current) return;
    const scroll = pageScroll.current;
    scroll.scrollTop = view === 'quick' || selectedId ? 0 : desktopScroll.current;
    if (!selectedId && view !== 'quick' && taskOrigin.current) {
      Array.from(scroll.querySelectorAll<HTMLButtonElement>('[data-task-id]'))
        .find(node => node.dataset.taskId === taskOrigin.current)?.focus({ preventScroll: true });
      taskOrigin.current = null;
    }
  }, [selectedId, view]);
  useEffect(() => {
    if (selectedId) taskHeading.current?.focus({ preventScroll: true });
  }, [selectedId]);
  const sessionDetails = useRef<HTMLDetailsElement>(null);
  const selected = tasks.find(task => task.id === selectedId);
  useEffect(()=>{setTaskIntent(current=>current?.taskId===selectedId?current:null);setDetailsTaskId(undefined);},[selectedId]);
  const selectedSessions = sessions.filter(session => session.task_id === selectedId);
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
  const currentGoal=useRef(goal);currentGoal.current=goal;
  const stateText = (state: string) => Object.hasOwn(c.phases, state) ? c.phases[state as keyof typeof c.phases]
    : Object.hasOwn(t, state) ? t[state as keyof typeof t] : t.unknown;
  const connectionById = new Map(connections.map(record => [record.id, record]));
  const projectById = new Map(projects.map(project => [project.id, project]));
  const sessionByTask = new Map<string, ManagedSession>();
  const outcomesUnknown = new Set<string>();
  for (const session of sessions) {
    if (session.state === 'outcome_unknown' || session.turn_state === 'outcome_unknown') outcomesUnknown.add(session.task_id);
    const prior = sessionByTask.get(session.task_id);
    if (!prior || session.updated_at > prior.updated_at) sessionByTask.set(session.task_id, session);
  }
  const observedState = (task: Task) => task.state === 'running' && outcomesUnknown.has(task.id) ? 'outcome_unknown' : task.state;
  const recentSession = selected ? sessionByTask.get(selected.id) : undefined;
  const selectedConnection = connectionById.get(readySession?.connection_id ?? recentSession?.connection_id ?? '');
  const sessionRevision = selectedSessions.map(session => `${session.id}:${session.revision}:${session.turn_state}`).join('|');
  const history = useTaskThreadHistory(selectedId, status === 'connected', sessionRevision);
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
  }, [runningTaskId, status, eventSequence]);
  const runBrief = runningTaskId && goalPhase?.taskId === runningTaskId ? goalPhase : undefined;
  const taskPhase = selected && (observedState(selected) === 'outcome_unknown' ? 'outcome_unknown' : runBrief?.state ?? selected.state);
  const needsRecovery = taskPhase === 'outcome_unknown' || uncertainTaskSend;
  const canCompose = !!readySession && !needsRecovery && (taskPhase === 'draft' || taskPhase === 'running');
  const closeWorkspacePanel = useCallback(() => setWorkspacePanel(null), []);
  const refresh = useCallback(async (silent = false) => {
    const request = ++refreshSequence.current;
    setTasksFresh(false); setSessionsFresh(false); setEventsFresh(false); setEventRead('loading');
    if (!silent) setStatus('connecting');
    try {
      const snapshot = await api.snapshot();
      if (request !== refreshSequence.current) return;
      const messageRecovery = snapshot.task_message_recovery;
      if (messageRecovery) {
        setMessageRecoveryUnavailable('error' in messageRecovery);
        if (!('error' in messageRecovery)) {
          setRecoveredMessages(messageRecovery.recovered);
          setUncertainSessions(new Set([
            ...messageRecovery.pending_sessions,
            ...messageRecovery.recovered.map(receipt => receipt.session_id),
          ]));
        }
      }
      setTasks(snapshot.tasks); setTasksFresh(true); setStatus('connected');
      const cursor = eventRequestCursor.current ?? Math.max(0, snapshot.sequence - 100);
      const [history, projectRecords, nextConnections, nextSessions] = await Promise.allSettled([api.events(cursor), api.projectsList(), sessionApi.connectionsList(), sessionApi.sessionsList()]);
      if (request !== refreshSequence.current) return;
      const failures: string[] = [];
      for (const result of [history, projectRecords, nextConnections, nextSessions]) {
        if (result.status === 'rejected') {
          const error: unknown = result.reason;
          failures.push(error instanceof Error ? error.message : String(error));
          if (!(error instanceof DaemonError) || ['AUTH_REQUIRED', 'PROVIDER_DISCONNECTED'].includes(error.code)) setStatus('disconnected');
        }
      }
      if (history.status === 'fulfilled') {
        const batch = history.value;
        setEventSequence(batch.sequence);
        setEvents(earlierEventWindow(batch.events, []).events); setWindowReplacement(null); setByteLimitedPage(!!batch.byte_limited); setEarliestCursor(cursor);
        setNextEventCursor(batch.next_cursor); setEventPageMore(batch.next_cursor < batch.sequence);
        setEventsFresh(!batch.gap);
        setEventRead(batch.gap ? 'error' : 'ready');
        if (batch.gap) { setEventGapObserved(true); failures.push(messages[language].eventGap); }
      }
      else setEventRead('error');
      if (projectRecords.status === 'fulfilled') setProjects(projectRecords.value);
      if (nextConnections.status === 'fulfilled') setConnections(nextConnections.value);
      if (nextSessions.status === 'fulfilled') { setSessions(nextSessions.value); setSessionsFresh(true); }
      setError(failures.join(' '));
    } catch (e) {
      if (request !== refreshSequence.current) return;
      setStatus('disconnected'); setEventRead('error'); setError(e instanceof Error ? e.message : String(e));
    }
  }, [language]);
  useEffect(() => { void refresh(); }, [refresh]);
  useEffect(() => {
    if (status !== 'connected' || busy || sendBusy || dialog || panel) return;
    function refreshOnFocus() { void refresh(true); }
    window.addEventListener('focus', refreshOnFocus);
    return () => window.removeEventListener('focus', refreshOnFocus);
  }, [status, busy, sendBusy, dialog, panel, refresh]);
  useEffect(() => {
    if (status !== 'connected' || busy || dialog || panel) return;
    if (!selectedId && !tasks.some(task => activeStates.has(task.state) || task.state === 'cancel_requested')) return;
    const timer = setTimeout(() => void refresh(true), 1500);
    return () => clearTimeout(timer);
  }, [tasks, selectedId, status, busy, dialog, panel, refresh]);
  useEffect(() => {
    document.documentElement.lang = language === 'zh' ? 'zh-CN' : 'en';
    try { localStorage.setItem('agentbaton.language', language); } catch { /* UI storage failure never changes execution authority. */ }
  }, [language]);
  const newTask = useCallback(() => {
    const project = projects.find(row => row.id === projectId);
    setCreation(current => current?.goal.trim() ? current : { goal: '', projectId: project && !project.archived ? project.id : '' });
    setDialog('create');
  }, [projectId, projects]);
  useEffect(() => {
    function shortcut(event: KeyboardEvent) {
      if (dialog || document.querySelector('[role="dialog"][aria-modal="true"]')) return;
      if (panel && event.key === 'Escape') {
        event.preventDefault();
        closeWorkspacePanel();
        return;
      }
      if (panel === 'settings') return;
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
        event.preventDefault();
        setWorkspacePanel(null);
        setQuery('');
        setDialog('search');
      }
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'n') {
        event.preventDefault();
        setWorkspacePanel(null);
        newTask();
      }
      if (event.key === 'Escape' && selectedId && !(event.target instanceof HTMLInputElement || event.target instanceof HTMLTextAreaElement)) setSelectedId(undefined);
    }
    document.addEventListener('keydown', shortcut);
    return () => document.removeEventListener('keydown', shortcut);
  }, [dialog, panel, selectedId, newTask, closeWorkspacePanel]);
  function errorText(e: unknown) {
    return (e instanceof Error ? e.message : String(e)) + (e instanceof DaemonError && e.sideEffectState === 'unknown' ? ' ' + t.sideEffectUnknown : '');
  }
  function showError(e: unknown) {
    setError(errorText(e));
  }
  async function createTask(source: 'guide' | 'conversion', goalText: string, targetProject: string, configure = false) {
    const text = goalText.trim();
    if (!text || busy || createInFlight.current || status !== 'connected' ||
      targetProject && (!projectById.has(targetProject) || projectById.get(targetProject)?.archived)) return;
    const fingerprint = JSON.stringify([source, text, targetProject]);
    const key = createKeys.current.get(fingerprint) ?? crypto.randomUUID();
    createKeys.current.set(fingerprint, key);
    const guide = source === 'guide';
    const reportError = guide ? setCreationError : setError;
    createInFlight.current = true;
    setBusy(true);
    reportError('');
    try {
      const task = targetProject ? await api.create(text, key, targetProject) : await api.create(text, key);
      createKeys.current.delete(fingerprint);
      if (guide) setCreation(null);
      else { setQuickSummary(''); setQuickSummaryProject(undefined); }
      setTasks(current => current.some(row => row.id === task.id) ? current : [task, ...current]);
      setGoal('');
      setSelectedId(task.id);
      setView('work');
      setTab('conversation');
      const continueToExecution = configure && !!task.project_id && task.project_id === targetProject;
      setTaskIntent(continueToExecution ? { taskId: task.id, projectId: task.project_id, action: 'workspace', key, guided: true } : null);
      setDialog(continueToExecution ? 'execution' : null);
      await refresh(true);
    } catch (e) {
      if (e instanceof DaemonError && (e.sideEffectState === 'none' || e.sideEffectState === 'not_started')) {
        createKeys.current.delete(fingerprint);
      }
      reportError(errorText(e));
    } finally {
      createInFlight.current = false;
      setBusy(false);
    }
  }
  async function sendTaskText(observedTask:Task,text:string,clearComposer=false) {
    const observed=readySession;
    if (!canCompose || !observed || !Number.isSafeInteger(observed.revision) || observed.revision<1 || currentTask.current?.id!==observedTask.id || !text.trim() || busy || sendBusyRef.current || sendLock.current || status!=='connected' || uncertainTaskSend) return;
    const selectionEpoch=selectionGeneration.current.epoch;
    sendLock.current=true;changeSendBusy(true);setError('');
    const taskStamp=(task:Task)=>JSON.stringify([task.id,task.project_id,task.revision,task.spec_revision,task.state,task.goal]);
    const sessionStamp=(session:ManagedSession)=>JSON.stringify([session.id,session.task_id,session.project_id,session.workspace_id,session.connection_id,session.grant_id,session.native_session_id,session.revision,session.state]);
    const fingerprint=JSON.stringify([taskStamp(observedTask),sessionStamp(observed),text]);
    const key=messageKeys.current.get(fingerprint)??crypto.randomUUID();messageKeys.current.set(fingerprint,key);
    let dispatched=false;
    try {
      const [task,session]=await Promise.all([api.taskGet(observedTask.id),sessionApi.sessionsGet(observed.id)]);
      const now=currentTask.current,nowSession=currentSessions.current.find(row=>row.id===observed.id);
      if (selectionGeneration.current.epoch!==selectionEpoch || !now || !nowSession || currentSessions.current.some(row=>row.task_id===observedTask.id&&uncertainCurrent.current.has(row.id)) || currentStatus.current!=='connected' || taskStamp(now)!==taskStamp(observedTask) || taskStamp(task)!==taskStamp(observedTask) || sessionStamp(nowSession)!==sessionStamp(observed) || sessionStamp(session)!==sessionStamp(observed) || session.task_id!==task.id || session.project_id!==task.project_id || !taskAllowsExecution(task) || session.state!=='ready') throw new Error(taskActionsMessages[language].changed);
      dispatched=true;
      const result=await sessionApi.sessionsSend(observed,text,key);
      if (!result || result.id!==observed.id || result.task_id!==observedTask.id || result.project_id!==observed.project_id || result.connection_id!==observed.connection_id || result.workspace_id!==observed.workspace_id || result.grant_id!==observed.grant_id || observed.native_session_id!==null&&result.native_session_id!==observed.native_session_id || !Number.isSafeInteger(result.revision) || result.revision<=observed.revision) throw new Error(taskActionsMessages[language].uncertain);
      messageKeys.current.delete(fingerprint);
      if(clearComposer&&selectionGeneration.current.epoch===selectionEpoch&&currentTask.current?.id===observedTask.id&&currentGoal.current===text)setGoal('');
      await acknowledgeTaskMessage(result.id, key).catch(() => { /* Refresh will show the retained receipt. */ });
      await refresh(true);
    } catch (e) {
      if(dispatched&&(!(e instanceof DaemonError)||e.code==='OUTCOME_UNKNOWN'||!['none','not_started'].includes(e.sideEffectState)))setUncertainSessions(current=>new Set([...current,observed.id]));
      if(selectionGeneration.current.epoch===selectionEpoch&&currentTask.current?.id===observedTask.id)showError(e);
    } finally {sendLock.current=false;changeSendBusy(false);}
  }
  async function sendTaskMessage(event:React.SubmitEvent<HTMLFormElement>) {
    event.preventDefault();if(selected)await sendTaskText(selected,goal,true);
  }
  function navigateTask(task:Task,action:TaskAction) {
    if(busy||selected?.id!==task.id||selected.project_id!==task.project_id)return;
    setTaskIntent({taskId:task.id,projectId:task.project_id,action,key:crypto.randomUUID(),goalRun:action==='review'?runBrief?.target:undefined});
    if(action==='workspace')setDialog('execution');
    else {setDetailsTaskId(task.id);setTab('details');setDialog(null);}
  }
  async function cancelTask(task: Task) {
    if(!['draft','running','outcome_unknown'].includes(task.state))return;
    setBusy(true); setError('');
    try { await api.cancel(task, crypto.randomUUID()); await refresh(); }
    catch (e) { showError(e); }
    finally { setBusy(false); }
  }
  async function loadEarlier() {
    setBusy(true);
    const request = ++refreshSequence.current;
    setEventsFresh(false); setEventRead('loading');
    try {
      const cursor = Math.max(0, earliestCursor - 100), batch = await api.events(cursor);
      if (request !== refreshSequence.current) return;
      if (batch.gap) { setEventGapObserved(true); setError(t.eventGap); setEventRead('error'); return; }
      const older = batch.events.filter(event => event.sequence <= earliestCursor);
      if (!older.length) { setEventGapObserved(true); setError(t.eventGap); setEventRead('error'); return; }
      const window = earlierEventWindow(older, events);
      setEventSequence(batch.sequence);
      setEvents(window.events); setWindowReplacement(window.reason); setByteLimitedPage(!!batch.byte_limited); setEarliestCursor(cursor); eventRequestCursor.current = cursor;
      setEventsFresh(true); setEventRead('ready');
      if (window.replaced || batch.byte_limited) { setNextEventCursor(batch.next_cursor); setEventPageMore(batch.next_cursor < batch.sequence); }
    } catch (e) {
      if (request === refreshSequence.current) { showError(e); setEventRead('error'); }
    }
    finally { setBusy(false); }
  }
  async function loadNextEvents() {
    setBusy(true);
    const request = ++refreshSequence.current;
    setEventsFresh(false); setEventRead('loading');
    try {
      const cursor = nextEventCursor, batch = await api.events(cursor);
      if (request !== refreshSequence.current) return;
      if (batch.gap || (batch.next_cursor <= cursor && batch.sequence > cursor)) { setEventGapObserved(true); setError(t.eventGap); setEventRead('error'); return; }
      setEventSequence(batch.sequence);
      setEvents(earlierEventWindow(batch.events, []).events); setWindowReplacement(null); setByteLimitedPage(!!batch.byte_limited); setEarliestCursor(cursor); setNextEventCursor(batch.next_cursor); setEventPageMore(batch.next_cursor < batch.sequence); eventRequestCursor.current = cursor;
      setEventsFresh(true); setEventRead('ready');
    } catch (e) {
      if (request === refreshSequence.current) { showError(e); setEventRead('error'); }
    }
    finally { setBusy(false); }
  }
  function openTask(id: string) {
    if (!selectedId && showingCanvas) {
      desktopScroll.current = pageScroll.current?.scrollTop ?? 0;
      taskOrigin.current = id;
    }
    eventRequestCursor.current = undefined; setSelectedId(id); setGoal(''); setTab('conversation'); setView('work'); setDialog(null);
  }
  function refreshLatestHistory() {
    eventRequestCursor.current = undefined;
    void refresh(true);
  }
  function openWorkspacePanel(next: WorkspacePanel) {
    const target = document.activeElement;
    panelOpener.current = target instanceof HTMLElement && target !== document.body ? target : null;
    setWorkspacePanel(next);
  }
  function toggleWorkspacePanel(next: WorkspacePanel) {
    if (panel === next) {
      closeWorkspacePanel();
      return;
    }
    panelOpener.current = null;
    setWorkspacePanel(next);
    if (next === 'history') {
      setHistoryFilter('all');
      setFocusedEventId(undefined);
      refreshLatestHistory();
    }
    if (next === 'settings') setSettingsSection('general');
  }
  function viewNotificationEvent(eventId: string) {
    setHistoryFilter('all');
    setFocusedEventId(eventId);
    setFocusedEventRequest(current => current + 1);
    openWorkspacePanel('history');
  }
  function navigate(next: View | 'history') {
    if (next === 'history') {
      if (panel !== 'history') {
        setHistoryFilter('all');
        openWorkspacePanel(next);
        setFocusedEventId(undefined);
        refreshLatestHistory();
      }
      return;
    }
    eventRequestCursor.current = undefined;
    setView(next); setSelectedId(undefined); setGoal('');
  }
  const filtered = tasks.filter(task => {
    const state = observedState(task);
    return (!projectId || task.project_id === projectId) && (filter === 'all'
      || (filter === 'active' ? activeStates.has(state) : filter === 'attention' ? attentionStates.has(state) : filter === 'drafts' ? state === 'draft' : finishedStates.has(state)));
  });
  const taskEvents = selected ? events.filter(event => event.aggregate_id === selected.id || selectedSessions.some(session => session.id === event.aggregate_id)) : [];
  const conversationEvents = history.events;
  const transcript = groupTranscript(conversationEvents, taskMessageText, 'session.message_queued');
  const displayedTurns = new Set(conversationEvents
    .filter(event => event.kind === 'session.message_queued')
    .map(event => (event.payload as { turn_id?: string } | null)?.turn_id));
  const recoveredForTask = recoveredMessages.filter(receipt => receipt.task_id === selected?.id);
  const recoveryLabels = language === 'zh'
    ? { received: '已找回任务消息回执', acknowledge: '确认已查看', review: '请确认已查看找回的回执，再发送下一条消息。', pending: '有任务消息等待核对回执。刷新可重新查询。', unavailable: '任务消息回执暂不可用。请刷新后再发送。' }
    : { received: 'Task message receipt recovered', acknowledge: 'Mark as seen', review: 'Mark the recovered receipt as seen before sending another message.', pending: 'A task message is awaiting its receipt. Refresh to check again.', unavailable: 'Task message recovery is unavailable. Refresh before sending.' };
  async function markMessageSeen(receipt: TaskMessageReceipt) {
    try {
      await acknowledgeTaskMessage(receipt.session_id, receipt.request_key);
      setRecoveredMessages(current => current.filter(row => row.session_id !== receipt.session_id || row.request_key !== receipt.request_key));
      if (currentTask.current?.id === receipt.task_id) {
        setGoal(text => text === receipt.text ? '' : text);
      }
      await refresh(true);
    } catch (failure) {
      showError(failure);
    }
  }
  const showingCanvas = view === 'work';
  const projectName = (id: string | undefined) => (id ? projectById.get(id)?.name : undefined) ?? t.localDrafts;
  const intentTask=taskIntent&&selectedId===taskIntent.taskId?tasks.find(task=>task.id===taskIntent.taskId&&task.project_id===taskIntent.projectId):undefined;
  const zh = language === 'zh';
  const closeDialog = () => {
    if (createInFlight.current && (dialog === 'create' || dialog === 'conversion')) return;
    setDialog(null);
    if (dialog === 'execution' && taskIntent?.guided) setTaskIntent(null);
    if (dialog === 'create') setCreationError('');
  };
  const progressFor = (task: Task) => task.state === 'draft' ? 0 : taskHasAcceptanceProjection(task) ? 100 : null;
  const selectedProgress = selected ? progressFor(selected) : null;
  const showTaskComposer = showingCanvas && !!selected && status === 'connected' &&
    tab === 'conversation' && (canCompose || !!goal && needsRecovery);
  const creationProject = creation?.projectId ? projectById.get(creation.projectId) : undefined;
  const canSaveCreation = status === 'connected' && !!creation?.goal.trim() && !busy &&
    (!creation.projectId || !!creationProject && !creationProject.archived);
  const taskThreadConnections = new Map(selectedSessions.map(session => [session.id, connectionById.get(session.connection_id)?.name]));
  const statusLabel = zh ? '状态' : 'Status';
  const progressLabel = zh ? '完成进度' : 'Completion progress';
  const unknownProgress = zh ? '未知' : 'Unknown';
  const dialogTitle = dialog === 'create' ? c.newTask : dialog === 'standalone' ? standaloneConversationMessages[language].title : dialog === 'projects' ? c.projectSettings : dialog === 'execution' ? c.execution : dialog === 'search' ? c.searchTasks : c.convertTitle;
  const matches = query.trim() ? tasks.filter(task => task.goal.toLocaleLowerCase().includes(query.trim().toLocaleLowerCase())) : tasks;
  const eventPager = <>{windowReplacement && <p role="status">{windowReplacement === 'bytes' ? t.windowBudget : t.windowLimit}</p>}{byteLimitedPage && <p role="status">{t.bytePageLimit}</p>}{eventPageMore && <div className="event-page-controls"><p className="hint">{t.eventPageMore}</p><button onClick={() => void loadNextEvents()} disabled={busy || status !== 'connected' || eventRead === 'loading'}>{t.nextEvents}</button></div>}</>;
  const connectionLabel = status === 'disconnected' ? c.offline : t[status];
  const connectionStatus = <span className={`connection task-notifications-connection ${status}`} role="status" title={connectionLabel}>
    <span className="status-dot" /><span className="connection-label">{connectionLabel}</span>
  </span>;
  const capabilityNav = <div className="filter-row" role="group" aria-label={workspaceCopy.categories}>
      {(['connections', 'skills', 'mcp'] as const).map(section => <button key={section} type="button" aria-pressed={capability === section} onClick={() => setCapability(section)}>{c.sections[section]}</button>)}
    </div>;
  const capabilityContent = <>
    {status === 'connecting' && <p role="status">{t.connecting}</p>}
    {status === 'disconnected' && <p role="status">{c.offline} <button type="button" onClick={() => void refresh()}>{t.reconnect}</button></p>}
    {capability === 'connections' && <Connections language={language} connected={status === 'connected'} compact workspace />}
    {capability === 'skills' && <ManagedSkills language={language} connected={status === 'connected'} workspace />}
    {capability === 'mcp' && <ManagedMcps language={language} connected={status === 'connected'} workspace />}
  </>;
  const journalLabels = c.journalFilters;
  const historyNav = <div className="filter-row" role="group" aria-label={journalLabels.label}>
    {(['all', 'capabilities', 'tasks', 'messages', 'approvals'] as const).map(kind =>
      <button type="button" key={kind} aria-pressed={historyFilter === kind} onClick={() => setHistoryFilter(kind)}>
        {kind === 'capabilities' ? t.capabilities : kind === 'all' ? zh ? '全部事件' : 'All events' : journalLabels[kind]}
      </button>)}
  </div>;
  const historyContent = <>
    <div className="workspace-history-toolbar section-heading">
      <h3>{historyFilter === 'all' ? zh ? '已记录的活动' : 'Recorded activity' : historyFilter === 'capabilities' ? t.capabilities : journalLabels[historyFilter]}</h3>
      {eventRead === 'loading' && <p role="status">{workspaceCopy.loading}</p>}
      {eventRead === 'error' && <p role="alert">{workspaceCopy.historyError}</p>}
      <button type="button" className="icon-button" disabled={eventRead === 'loading' || busy} onClick={refreshLatestHistory} aria-label={t.refresh} title={t.refresh}><Icon name="refresh" /></button>
    </div>
    {(eventRead === 'ready' || events.length > 0) && <EventList
      events={events} language={language} filter={historyFilter} empty={t.noEvents} focusedEventId={focusedEventId} focusRequest={focusedEventRequest}
      capabilityEvents connectionName={id => connectionById.get(id)?.name}
      taskName={id => tasks.find(task => task.id === id || sessions.some(session => session.id === id && session.task_id === task.id))?.goal} />}
    {eventPager}
    {earliestCursor > 0 && <button onClick={() => void loadEarlier()} disabled={busy || status !== 'connected' || eventRead === 'loading'}>{t.earlier}</button>}
  </>;
  const settingsNav = <div className="filter-row" role="group" aria-label={workspaceCopy.sections}>{(['general','hosts'] as const).map(section =>
      <button key={section} type="button" aria-pressed={settingsSection === section} onClick={() => setSettingsSection(section)}>{c.sections[section]}</button>)}</div>;
  const languageSelect = <select id="ui-language" value={language} onChange={event => setLanguage(event.target.value as Language)}><option value="en">English</option><option value="zh">简体中文</option></select>;
  const settingsContent = <>
    <h3 className="workspace-settings-heading">{c.sections[settingsSection]}</h3>
    {settingsSection === 'general' && <dl className="workspace-settings">
      <div><dt><label htmlFor="ui-language">{t.language}</label><small>{zh ? '选择界面语言' : 'Choose the interface language'}</small></dt><dd>{languageSelect}</dd></div>
      <div className="workspace-appearance">
        <dt id="workspace-appearance-label">{c.appearance}</dt>
        <dd><WorkspaceAppearance theme={theme} onChange={selectTheme} previewTitle={c.themePreview} previewState={t.running} /></dd>
      </div>
    </dl>}
    {settingsSection === 'hosts' && <Hosts inline language={language} daemonConnected={status === 'connected'} session={hostRegistration} />}
  </>;
  return <>
  <div inert={!!panel} className="shell workspace-shell">
    <header className="appbar"><div className="brand"><svg className="brandmark" viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M3 19 11 4h5L8 19Zm9 1 7-13h4l-7 13Z" /></svg><span>AgentBaton</span></div>
      <nav className="workspace-nav" aria-label={language === 'zh' ? '主导航' : 'Main navigation'}>
        <button type="button" aria-current={showingCanvas ? 'page' : undefined} aria-label={workspaceCopy.workspace} title={workspaceCopy.workspace} onClick={() => navigate('work')}><Icon name="grid" /></button>
        <button type="button" aria-current={view === 'quick' ? 'page' : undefined} aria-label={c.quick} title={c.quick} onClick={() => navigate('quick')}><Icon name="chat" /></button>
      </nav>
      <div className="location" />
      <button type="button" className="icon-button" aria-label={c.projectSettings} title={c.projectSettings} onClick={() => setDialog('projects')}><Icon name="folder" /></button>
      <button type="button" className="icon-button" aria-label={c.search} title={`${c.search} (⌘K)`} onClick={() => { setQuery(''); setDialog('search'); }}><Icon name="search" /></button>
      <button type="button" className="icon-button" aria-label={t.refresh} title={t.refresh}
        disabled={busy || status !== 'connected' || !tasksFresh} onClick={() => void refresh(true)}><Icon name="refresh" /></button>
      <TaskNotifications tasks={tasks} sessions={sessions} events={events} language={language} observation={{ connected: status === 'connected', tasksFresh, sessionsFresh, eventsFresh, eventSequence, eventLimited: eventGapObserved || earliestCursor > 0 || eventPageMore || byteLimitedPage || windowReplacement !== null }} onOpenTask={openTask} onViewEvent={viewNotificationEvent} /></header>
    <main className="main"><div ref={pageScroll} className={`page-scroll${showTaskComposer ? ' has-composer' : ''}`}><div className="canvas">
      {messageRecoveryUnavailable && <p role="status">{recoveryLabels.unavailable}</p>}
      {!selected && uncertainSessions.size > recoveredMessages.length && <p role="status">{recoveryLabels.pending}</p>}
      {!selected && recoveredMessages.map(receipt => (
        <p key={receipt.turn_id} role="status">
          <button type="button" onClick={() => openTask(receipt.task_id)}>{recoveryLabels.received}</button>
        </p>
      ))}
      {status === 'disconnected' ? <section className="disconnected-panel">
        <button type="button" className="primary" onClick={() => void refresh()}>{t.reconnect}</button>
        {tasks.length > 0 && <span>{c.cachedTasks}</span>}
        {error && <details><summary>{c.connectedHelp}</summary><pre>{error}</pre></details>}
      </section> : error && <p className="error" role="alert">{error}</p>}
      {showingCanvas && !selected && <>
        {(!!projectId || filter !== 'all') && <div className="page-heading"><h1>{projectId ? projectName(projectId) : c.yourTasks}</h1>
          {filter !== 'all' && <button className="text-button" onClick={() => setFilter('all')}>{c.clearFilters}</button>}
          {projects.some(project => !project.archived) && <label className="workspace-project-filter">
            <span className="sr-only">{t.projects}</span>
            <select value={projectId} onChange={event => { setProjectId(event.target.value); }}>
              <option value="">{c.allProjects}</option>
              {projects.filter(project => !project.archived || project.id === projectId).map(project =>
                <option key={project.id} value={project.id} disabled={project.archived}>{project.name}</option>)}
            </select>
          </label>}
        </div>}
        <div className="task-grid">
          <button type="button" className="task-card new-task-card" data-testid="new-task-card" onClick={newTask} title={c.newTask + ' (⌘N)'}>
            <span className="new-task-mark"><Icon name="plus" /></span>
            <h2>{c.newTask}</h2>
          </button>
          {filtered.map((task, index) => {
            const session = sessionByTask.get(task.id);
            const state = observedState(task);
            const agent = session ? connectionById.get(session.connection_id)?.name : undefined;
            const progress = session?.turn_state === 'completed' && state === 'running' ? [agent, c.replyRecorded].filter(Boolean).join(' · ') : undefined;
            const taskState = <span className={`task-state state-${state}`}><span className="status-dot" />{stateText(state)}</span>;
            const percent = progressFor(task);
            const progressText = percent === null ? unknownProgress : percent + '%';
            const description = [stateText(state), progressLabel + ' ' + progressText, progress].filter(Boolean).join(' · ');
            return <button className="task-card" data-testid="task-card" data-task-id={task.id} data-state={state}
              key={task.id} onClick={() => openTask(task.id)} onPointerMove={event => {
                if (event.pointerType !== 'mouse') return;
                const tile = event.currentTarget;
                const bounds = tile.getBoundingClientRect();
                tile.style.setProperty('--light-x', `${event.clientX - bounds.left}px`);
                tile.style.setProperty('--light-y', `${event.clientY - bounds.top}px`);
              }} onPointerLeave={event => {
                event.currentTarget.style.removeProperty('--light-x');
                event.currentTarget.style.removeProperty('--light-y');
              }} title={task.goal} aria-label={c.openTask + ': ' + task.goal}
              aria-description={description}>
              <WorkspaceMeter value={percent} position={index} />
              <h2>{task.goal}</h2>
              {taskState}
            </button>;
          })}
        </div>
        {filtered.length === 0 && status === 'connected' && <p className="canvas-empty">
          {filter === 'all' ? projectId ? c.emptyProject : c.emptyTasks : c.noMatches}
          {filter !== 'all' && <button type="button" className="text-button" onClick={() => setFilter('all')}>{c.clearFilters}</button>}
        </p>}
      </>}
      {showingCanvas && selected && <section className="task-thread" data-testid="task-thread" data-task-id={selected.id}><div className="thread-back"><button className="text-button" onClick={() => setSelectedId(undefined)}><Icon name="back" />{c.back}</button></div><div className="thread-heading"><h1 ref={taskHeading} tabIndex={-1}>{selected.goal}</h1></div>
        <aside className="workspace-task-summary" aria-label={zh ? '任务概览' : 'Task overview'}><dl>
          <div><dt>{statusLabel}</dt><dd><span className={`task-state state-${taskPhase}`}><span className="status-dot" />{stateText(taskPhase!)}</span></dd></div>
          <div><dt>{t.project}</dt><dd>{projectName(selected.project_id)}</dd></div>
          <div className="workspace-summary-progress"><dt>{progressLabel}</dt><dd>
            {selectedProgress === null ? unknownProgress : <><progress max={100} value={selectedProgress} aria-hidden="true" />{selectedProgress}%</>}
          </dd></div>
        </dl></aside>
        <div className="thread-tabs" role="tablist" aria-label={language === 'zh' ? '任务内容' : 'Task content'}>{(['conversation', 'artifacts', 'details'] as const).map(item => <button key={item} role="tab" aria-selected={tab === item} tabIndex={tab === item ? 0 : -1} id={`tab-${item}`} aria-controls={`panel-${item}`} onKeyDown={event => {
        const order: Tab[] = ['conversation', 'artifacts', 'details'];
        const index = order.indexOf(item);
        const next = event.key === 'ArrowRight' ? order[(index + 1) % order.length] : event.key === 'ArrowLeft' ? order[(index + order.length - 1) % order.length] : event.key === 'Home' ? order[0] : event.key === 'End' ? order[order.length - 1] : null;
        if (next) { event.preventDefault(); setTab(next); if(next==='details')setDetailsTaskId(selected.id); document.getElementById(`tab-${next}`)?.focus(); }
      }} onClick={() => {setTab(item);if(item==='details')setDetailsTaskId(selected.id);}}>{c[item]}</button>)}</div><div role="tabpanel" id={`panel-${tab}`} aria-labelledby={`tab-${tab}`}>
        {tab === 'conversation' && <>
          {selected.state === 'draft' && !selectedSessions.length ? <>
            <div className="conversation"><article className="agent-message"><header>
              <strong>{zh ? '任务状态' : 'Task status'}</strong><WorkspaceTime timestamp={selected.updated_at} language={language} />
            </header><p>{zh ? '待配置执行。' : 'Execution is awaiting configuration.'}</p></article></div>
            <div className="workspace-task-actions">
              <button className="primary" disabled={busy || status !== 'connected'} onClick={() => navigateTask(selected, 'workspace')}>{c.configure}</button>
              <button type="button" onClick={() => navigate('history')}>{zh ? '查看历史' : 'View history'}</button>
            </div>
          </> : <>
            {taskPhase === 'awaiting_acceptance' || taskPhase === 'awaiting_approval' ? <div className="task-next">
              <div><p>{runBrief?.expired ? c.reviewExpired : c.reviewReason}</p>
                {!!runBrief?.artifacts?.length && <ul className="task-artifacts-brief">{runBrief.artifacts.map(path => <li key={path}><code>{path}</code></li>)}</ul>}
              </div><button className="primary" onClick={() => navigateTask(selected, 'review')}>{c.review}</button>
            </div> : taskPhase === 'blocked' ? <div className="task-next">
              <p>{runBrief?.blocker ?? c.blockedReason}</p><button onClick={() => navigateTask(selected, 'review')}>{c.viewEvidence}</button>
            </div> : needsRecovery ? <div className="task-next">
              <p>{recoveredForTask.length ? recoveryLabels.review : recentSession?.last_error === 'daemon_restart_requires_reconciliation' ? c.taskRestartUnknown : c.taskSessionUnknown}</p>
              <button type="button" onClick={() => {
                void refresh(true);
                if (sessionDetails.current) {
                  sessionDetails.current.open = true;
                  sessionDetails.current.querySelector('summary')?.focus();
                } else if (selected.project_id) navigateTask(selected, 'review');
              }}>{c.reconcile}</button>
            </div> : null}
            <div className="conversation" aria-busy={history.loading}>
              {history.before !== null && <button className="text-button" type="button" disabled={history.loading || status !== 'connected'} onClick={history.loadEarlier}>{c.olderMessages}</button>}
              {history.detached && <button type="button" disabled={history.loading || status !== 'connected'} onClick={history.loadLatest}>{c.latestMessages}</button>}
              {history.moreRecent && <button type="button" disabled={status !== 'connected'} onClick={history.loadRecent}>{c.newerMessages}</button>}
              {history.error && <div role="alert" className="task-next"><p>{c.historyError}</p><button type="button" disabled={status !== 'connected'} onClick={history.retry}>{t.refresh}</button></div>}
              {history.loading && <p role="status">{c.loadingMessages}</p>}
              {history.replaced && <p role="status">{c.historyWindow}</p>}
              {history.ready && !transcript.length && !recoveredForTask.length && <p>{c.noMessages}</p>}
              {transcript.map(({first, user, text}, index) => !(index === 0 && user && history.before === null && text === selected.goal) &&
                <article className={user ? 'user-message' : 'agent-message'} key={first.event_id}>
                  <header><strong>{user ? zh ? '你' : 'You' : taskThreadConnections.get(first.aggregate_id) ?? 'Agent'}</strong><WorkspaceTime timestamp={first.occurred_at} language={language} /></header>
                  <p>{text}</p>
                </article>)}
              {recoveredForTask.map(receipt => <article className="user-message" key={receipt.turn_id}>
                {!displayedTurns.has(receipt.turn_id) && <p>{receipt.text}</p>}
                <p role="status">{recoveryLabels.received}</p>
                <button type="button" onClick={() => void markMessageSeen(receipt)}>{recoveryLabels.acknowledge}</button>
              </article>)}
            </div>
            {!!selectedSessions.length && <details className="observable-events" ref={sessionDetails}><summary>{c.eventDetails}</summary>
              {selectedSessions.map(session => <p key={session.id}>{recordedSessionState(session, language)} · <code>{session.id}</code>{session.last_error && <span> · {session.last_error}</span>}</p>)}
              {conversationEvents.filter(event => taskMessageText(event) !== sessionEventText(event)).map(event => event.kind === 'session.message_queued' && <pre key={event.event_id}>{sessionEventText(event)}</pre>)}
              <EventList events={taskEvents} empty={t.noEvents} language={language} taskName={() => selected.goal} />
              <button className="text-button" onClick={() => navigate('history')}>{t.history}</button>
            </details>}
            {(selectedSessions.length > 0 || selected.state !== 'draft') && <details className="secondary-section">
              <summary>{c.taskActions}</summary>
              <TaskActions task={selected} language={language} busy={busy} sendBusy={sendBusy} connected={status==='connected'} canSend={canCompose} recipient={readySession ? `${selectedConnection?.name ?? readySession.connection_id} · ${readySession.id}` : undefined} multipleSessions={readySessions.length>1} uncertain={needsRecovery} onNavigate={navigateTask} onSend={task=>void sendTaskText(task,task.goal)} />
            </details>}
          </>}
        </>}
        {tab === 'artifacts' && <>
          <ArtifactValidation key={selected.id} task={selected} sessions={sessions} language={language} connected={status === 'connected'} />
          <details className="secondary-section"><summary>{c.advancedValidation}</summary>
            <DataContractValidation key={`data-${selected.id}`} task={selected} sessions={sessions} language={language} connected={status === 'connected'} />
            <CommandValidation key={`command-${selected.id}`} task={selected} sessions={sessions} language={language} connected={status === 'connected'} />
          </details>
          {selected.state === 'accepted' && status === 'connected' && <TaskExperienceProposal task={selected} language={language} project={projectById.get(selected.project_id ?? '')} selectedProjectId={projectId} />}
        </>}
        {(tab === 'details'||detailsTaskId===selected.id) && <div className="task-details" hidden={tab!=='details'}>
          <div className="task-facts"><span>{projectName(selected.project_id)}</span>{selectedConnection && <span>{selectedConnection.name}</span>}</div>
          {taskIntent?.action !== 'review' && <TaskCodeWorkspace key={`code-workspace-${selected.id}`} task={selected} language={language} connected={status === 'connected'} />}
          <GoalPlanning key={`goal-${selected.id}`} navigation={intentTask?.id===selected.id&&taskIntent?.action!=='workspace'?{target:taskIntent!.action==='review'?'execution':'plan',requestId:taskIntent!.key, goalRun:taskIntent!.goalRun}:undefined} task={selected} language={language} connected={status === 'connected'} />
          {taskIntent?.action === 'review' && <TaskCodeWorkspace key={`review-workspace-${selected.id}`} task={selected} language={language} connected={status === 'connected'} />}
          <TaskPlanSummary key={selected.id} task={selected} language={language} connected={status === 'connected'} />
          {selected.project_id && <details className="secondary-section"><summary>{c.deliveryTools}</summary>
            <TaskIntegration key={`integration-${selected.id}`} task={selected} language={language} connected={status === 'connected'} />
            <FactoryRuntime key={`factory-${selected.id}`} task={selected} language={language} connected={status === 'connected'} />
          </details>}
          {['draft','running','outcome_unknown'].includes(selected.state) && <button disabled={busy || status !== 'connected'} title={t.cancelHelp} onClick={() => void cancelTask(selected)}>{t.cancel}</button>}
          <details className="secondary-section"><summary>{c.advancedDetails}</summary>
            <dl><dt>{t.taskId}</dt><dd><code>{selected.id}</code></dd><dt>{t.revision}</dt><dd>{selected.revision}</dd><dt>{c.sessionState}</dt><dd><code>{selected.state}</code></dd><dt>{t.updated}</dt><dd>{selected.updated_at}</dd></dl>
          </details>
        </div>}
      </div></section>}
      {view === 'quick' && <QuickConversation workspace standalone={<button type="button" disabled={busy} onClick={()=>setDialog('standalone')}>{standaloneConversationMessages[language].entry}</button>} language={language} connected={status === 'connected'} busy={busy||sendBusy||messageRecoveryUnavailable} tasks={tasks} sessions={sessions} connections={connections} uncertainSessions={uncertainSessions} onUncertain={id=>setUncertainSessions(current=>new Set([...current,id]))} onBusy={changeSendBusy} refresh={()=>refresh(true)} summary={quickSummary} summaryProject={quickSummaryProject} onSummary={(text,sourceProject)=>{setQuickSummary(text);if(sourceProject!==undefined)setQuickSummaryProject(sourceProject);}} onConvert={(summary,sourceProject)=>{ const targetProject=sourceProject === undefined ? projectId : sourceProject === 'local' ? '' : sourceProject; setConversionProject(targetProject); setConversionSource(sourceProject); setConversionSummary(summary); setDialog('conversion'); }} />}
    </div></div>
    {showTaskComposer && <div className="composer-wrap">
      <form className="composer" data-testid="task-message-form" onSubmit={sendTaskMessage}>
        <div className="composer-entry">
          <span className="workspace-composer-mark"><Icon name="chat" /></span>
          <label className="sr-only" htmlFor="task-message">{c.message}</label>
          <textarea data-testid="task-message-input" id="task-message" disabled={busy || sendBusy || !canCompose} value={goal} maxLength={16384}
            onChange={event => setGoal(event.target.value)}
            onKeyDown={event => { if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) { event.preventDefault(); event.currentTarget.form?.requestSubmit(); } }}
            placeholder={c.messagePlaceholder} required rows={2} />
        </div>
        <div className="composer-controls">
          <span className="sr-only">{selectedConnection?.name}</span>
          <button type="submit" className="send-button primary" aria-label={c.send} title={c.send + ' (Enter)'}
            disabled={busy || sendBusy || !goal.trim() || !canCompose}>{c.send}<Icon name="send" /></button>
        </div>
      </form>
    </div>}
    </main>
    {dialog && <ContextDialog key={dialog === 'execution' && taskIntent?.guided ? 'guided-execution' : 'dialog'} title={dialogTitle} closeLabel={c.close} onClose={closeDialog} wide={dialog === 'execution'}>
      {dialog === 'create' && creation && <form className="task-creation-form" data-testid="task-creation-form" onSubmit={event => {
        event.preventDefault();
        const submitter = (event.nativeEvent as SubmitEvent).submitter;
        const configure = submitter instanceof HTMLButtonElement && submitter.value === 'configure';
        if (canSaveCreation) void createTask('guide', creation.goal, creation.projectId, configure);
      }}>
        <div className="task-creation-step">
          <p>{c.creation.stepOne}</p><h3>{c.creation.goalStep}</h3>
        </div>
        {creationError && <p className="error" role="alert">{creationError}</p>}
        {status !== 'connected' && <p role="status">{connectionLabel} {status === 'disconnected' &&
          <button type="button" onClick={() => void refresh()}>{t.reconnect}</button>}</p>}
        <label htmlFor="task-creation-goal">{t.goal}</label>
        <textarea id="task-creation-goal" data-dialog-autofocus value={creation.goal} rows={4} maxLength={8192} required disabled={busy}
          placeholder={c.creation.goalPlaceholder} onChange={event => setCreation({ ...creation, goal: event.target.value })} />
        <label htmlFor="task-creation-project">{t.project}</label>
        <select id="task-creation-project" value={creation.projectId} disabled={busy}
          onChange={event => setCreation({ ...creation, projectId: event.target.value })}>
          <option value="">{c.creation.unassigned}</option>
          {projects.map(project => <option key={project.id} value={project.id} disabled={project.archived}>{project.name}{project.archived ? ' (' + t.archived + ')' : ''}</option>)}
        </select>
        {!creation.projectId && <p className="hint">{c.creation.projectHelp}</p>}
        <div className="task-creation-actions">
          <button type="submit" data-testid="save-task-draft" className={creation.projectId ? undefined : 'primary'} disabled={!canSaveCreation}>{c.creation.save}</button>
          {creation.projectId && <button type="submit" value="configure" data-testid="save-configure-task" className="primary" disabled={!canSaveCreation}>{c.creation.continue}<Icon name="arrow" /></button>}
        </div>
      </form>}
      {dialog === 'execution' && taskIntent?.guided && intentTask && <div className="task-creation-step task-creation-execution">
        <p>{c.creation.stepTwo}</p><h3 tabIndex={-1} data-dialog-autofocus>{c.creation.executionStep}</h3>
        <p>{intentTask.goal}</p><button type="button" className="text-button" data-testid="finish-task-configuration" onClick={closeDialog}>{c.creation.finishLater}</button>
      </div>}
      {dialog === 'projects' && <>
        <div className="workspace-project-controls">
          <div><label htmlFor="workspace-project">{t.projects}</label><select id="workspace-project" data-dialog-autofocus value={projectId} onChange={event => { setProjectId(event.target.value); }}>
            <option value="">{c.allProjects}</option>
            {projects.filter(project => !project.archived || project.id === projectId).map(project =>
              <option key={project.id} value={project.id} disabled={project.archived}>{project.name}</option>)}
          </select></div>
          <div><label htmlFor="workspace-task-status">{c.filters}</label><select id="workspace-task-status" value={filter} onChange={event => setFilter(event.target.value as Filter)}>
            {(['all', 'active', 'attention', 'drafts', 'done'] as const).map(item => <option value={item} key={item}>{c[item]}</option>)}
          </select></div>
        </div>
        <Projects projects={projects} selectedId={projectId} onSelect={id => { setProjectId(id); }} refresh={refresh} connected={status === 'connected'} language={language} />
      </>}
      {dialog === 'standalone' && <StandaloneConversations language={language} connected={status==='connected'} onBusy={setBusy} onConvert={(summary,sourceProject)=>{setConversionProject(sourceProject==='local'?'':sourceProject);setConversionSource(sourceProject);setConversionSummary(summary);setDialog('conversion');}} />}
      {dialog === 'execution' && (taskIntent?.action==='workspace'&&!intentTask?<p>{taskActionsMessages[language].missing}</p>:<ManagedSessions fixedTaskContext={taskIntent?.action === 'workspace' && !!intentTask?.project_id && intentTask.project_id !== 'local'} sharedSendBusy={sendBusy||messageRecoveryUnavailable} onSendBusyChange={changeSendBusy} uncertainSessions={uncertainSessions} onUncertain={id=>setUncertainSessions(current=>new Set([...current,id]))} key={taskIntent?.action==='workspace'?taskIntent.taskId:'execution'} initialTaskId={taskIntent?.action==='workspace'?intentTask?.id:selected?.id} language={language} connected={status === 'connected'} projects={projects} tasks={taskIntent?.action==='workspace'&&intentTask?[intentTask]:tasks} projectId={taskIntent?.action==='workspace'?intentTask?.project_id??'':selected?.project_id ?? projectId} onProjectChange={id => { setProjectId(id); }} refreshTasks={refresh} />)}
      {dialog === 'search' && <>
        <label className="sr-only" htmlFor="task-search">{c.searchTasks}</label>
        <input id="task-search" value={query} onChange={event => setQuery(event.target.value)} placeholder={c.searchPlaceholder} data-dialog-autofocus onKeyDown={event => {
          if (event.key === 'Enter' && !event.nativeEvent.isComposing && matches[0]) { event.preventDefault(); openTask(matches[0].id); }
        }} />
        {matches.length ? <ul className="search-results">{matches.map(task => <li key={task.id}>
          <button onClick={() => openTask(task.id)} title={task.goal}><span>{task.goal}</span><small>{projectName(task.project_id)}</small><span className="task-state">{stateText(observedState(task))}</span></button>
        </li>)}</ul> : <p>{c.noMatches}</p>}
      </>}
      {dialog === 'conversion' && <>{error && <div className="error" role="alert"><strong>{t.error}</strong><p>{error}</p></div>}<label htmlFor="conversion-summary">{c.summary}</label><textarea id="conversion-summary" data-dialog-autofocus rows={5} value={conversionSummary} maxLength={8192} onChange={event => { setConversionSummary(event.target.value); }} /><label>{t.project}<select value={conversionProject ?? ''} onChange={event => { setConversionProject(event.target.value); }}>
        <option value="">{t.localDrafts}</option>{projects.filter(project => !project.archived || project.id === conversionProject).map(project => <option key={project.id} value={project.id} disabled={project.archived}>{project.name}</option>)}
      </select></label>
      {conversionSource !== undefined && (conversionSource === 'local' ? '' : conversionSource) !== conversionProject &&
        <p>{c.convertSource} · {projectName(conversionSource)}. {c.convertCrossProject}</p>}
      <button className="primary" disabled={busy || status !== 'connected' || !conversionSummary.trim() || !!projectById.get(conversionProject ?? '')?.archived} onClick={() => void createTask('conversion', conversionSummary, conversionProject ?? '')}>{c.createDraft}</button></>}
    </ContextDialog>}
  </div>
  <WorkspaceDock panel={panel} labels={{ capabilities: t.capabilities, history: t.history, settings: workspaceCopy.settings }}
    navigationLabel={workspaceCopy.tools} closeLabel={c.close} connection={connectionStatus}
    categories={panel === 'capabilities' ? capabilityNav : panel === 'history' ? historyNav : settingsNav}
    opener={panelOpener} onToggle={toggleWorkspacePanel} onClose={closeWorkspacePanel}>
    {panel === 'capabilities' && capabilityContent}
    {panel === 'history' && historyContent}
    {panel === 'settings' && settingsContent}
  </WorkspaceDock>
  </>;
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
  'session.runtime_bound': ['Runtime configuration bound', '已绑定运行时配置'],
};
const capabilityEventLabels: Record<string, [string, string]> = {
  'connection.managed_skill_created': ['Managed Skill connection recorded', '已记录托管 Skill 连接'],
  'connection.managed_mcp_created': ['Managed MCP connection recorded', '已记录托管 MCP 连接'],
  'connection.probe_authorized': ['Version probe authorized', '已授权版本探测'],
  'connection.probe_finished': ['Version probe recorded', '已记录版本探测'],
  'connection.probe_retry_authorized': ['Version probe retry authorized', '已授权重试版本探测'],
  'connection.probe_retry_finished': ['Version probe retry recorded', '已记录重试版本探测'],
  'connection.initial_probe_not_started': ['Version probe did not start', '版本探测未启动'],
  'mcp_diagnostic.observed': ['MCP diagnostic recorded', '已记录 MCP 诊断结果'],
};
const capabilityKinds = /^(connection|mcp_diagnostic)\./;
const managedMcpEvent = 'session.mcp_tool_observed';
const mcpObservationLabels = {
  started: ['MCP tool started', 'MCP 工具已开始'],
  completed: ['MCP tool completed', 'MCP 工具已完成'],
  failed: ['MCP tool failed', 'MCP 工具调用失败'],
} as const;
const mcpObservationFields = [
  'session_id', 'turn_id', 'connection_id', 'attempt_id', 'config_revision',
  'runtime_snapshot_id', 'native_turn_ref', 'tool_call_ref', 'server', 'tool',
] as const;
type McpObservation = Record<typeof mcpObservationFields[number], string> & {
  state: keyof typeof mcpObservationLabels;
};

function mcpObservation(event: JournalEvent): McpObservation | undefined {
  const {payload} = event;
  if (event.kind !== managedMcpEvent || event.source !== 'provider_runtime'
      || !payload || typeof payload !== 'object' || Array.isArray(payload)) return;
  const row = payload as Record<string, unknown>;
  const {state} = row;
  if (row.session_id !== event.aggregate_id || Object.keys(row).length !== mcpObservationFields.length + 1
      || (state !== 'started' && state !== 'completed' && state !== 'failed')) return;
  const fields = mcpObservationFields.map(field => [field, row[field]] as const);
  if (fields.some(([, value]) => typeof value !== 'string' || value.length === 0
      || value.length > 512 || /[\x00-\x1f\x7f]/.test(value))) return;
  const evidence = Object.fromEntries(fields) as Omit<McpObservation, 'state'>;
  if (!/^[a-z0-9_-]{1,64}$/.test(evidence.server) || !/^[a-zA-Z0-9_.-]{1,64}$/.test(evidence.tool)
      || !/^[a-f0-9]{64}$/.test(evidence.native_turn_ref) || !/^[a-f0-9]{64}$/.test(evidence.tool_call_ref)) return;
  return {...evidence, state};
}


function EventList({ events, empty, language, taskName, focusedEventId, focusRequest = 0, capabilityEvents, connectionName, filter = 'all' }: {
  events: JournalEvent[]; empty: string; language: Language; taskName: (id: string) => string | undefined;
  focusedEventId?: string; focusRequest?: number;
  capabilityEvents?: boolean; connectionName?: (id: string) => string | undefined; filter?: JournalFilter;
}) {
  const list = useRef<HTMLUListElement>(null);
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
      || filter === 'capabilities' && !capabilityKinds.test(event.kind) && !mcpObservation(event)
      || filter === 'approvals' && !/^(approval|execution_grant)\./.test(event.kind)) continue;
    const previous = groups.at(-1);
    if (event.kind.endsWith('.update') && previous?.[0].kind === event.kind && previous[0].aggregate_id === event.aggregate_id) previous.push(event);
    else groups.push([event]);
  }
  const labels = canvasMessages[language].journalFilters;
  return <section className="events">
    {groups.length ? <ul ref={list} className="journal-list">{groups.reverse().map(group => {
    const event = group.at(-1)!;
    const mcp = mcpObservation(event);
    const titles = mcp ? mcpObservationLabels[mcp.state] : eventLabels[event.kind] ?? (capabilityEvents ? capabilityEventLabels[event.kind] : undefined);
    const label = titles?.[zh ? 1 : 0] ?? (zh ? '已记录事件' : 'Recorded event');
    const date = new Date(event.occurred_at);
    const name = taskName(event.aggregate_id) ?? (capabilityEvents && capabilityKinds.test(event.kind) ? connectionName?.(event.aggregate_id) : undefined);
    return <li key={event.event_id}><details><summary>
      {capabilityEvents && <span className="workspace-event-chevron" aria-hidden="true" />}
      <span className="journal-title">{label}{group.length > 1 ? ` ×${group.length}` : ''}</span>{mcp && <span className="journal-object">{mcp.server} / {mcp.tool}</span>}{name && <span className="journal-object">{name}</span>}
      {capabilityEvents ? <WorkspaceTime timestamp={event.occurred_at} language={language} /> :
        <time dateTime={event.occurred_at}>{Number.isNaN(+date) ? '—' : time.format(date)}</time>}
    </summary>{group.map(entry => <section id={`journal-event-${entry.event_id}`} key={entry.event_id}>
      <p><code>{entry.kind}</code> <code>#{entry.sequence}</code> <time>{entry.occurred_at}</time></p>{entry.kind === managedMcpEvent
        ? mcp && <pre>{JSON.stringify({...entry, payload: mcp}, null, 2)}</pre>
        : <pre>{JSON.stringify(entry, null, 2)}</pre>}
    </section>)}</details></li>;
  })}</ul> : <p>{filter === 'all' ? empty : labels.empty}</p>}</section>;
}

function WorkspaceTime({ timestamp, language }: { timestamp: string; language: Language }) {
  const date = new Date(timestamp);
  if (Number.isNaN(+date)) return <time>—</time>;
  return <time dateTime={timestamp} title={date.toLocaleString(language)}>
    {date.toLocaleTimeString(language, { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' })}
  </time>;
}
