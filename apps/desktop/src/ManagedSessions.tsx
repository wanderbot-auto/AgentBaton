import { Button, Disclosure, DisclosureLabel, Fieldset, Form, Input, Select, SelectOption, Textarea, Title } from './ui';
import { useCallback, useEffect, useRef, useState } from 'react';
import { api, acknowledgeTaskMessage, DaemonError, type JournalEvent, type ManagedWorkspace, type Project, type Task } from './api';
import { sessionApi, type ExecutionGrant, type ManagedSession, type NamedConnection } from './session-api';
import { sessionMessages } from './session-i18n';
import { messages, type Language } from './i18n';
import { parseTaskWithWorkspaceBinding } from './task-workspace-binding-wire';
import { parseCodeWorkspacePreparation, type CodeWorkspacePreparation } from './workspace-preparation-wire';
import { TaskCodeWorkspace, taskWorkspacePreparationUnresolved } from './TaskCodeWorkspace';
import { taskCodeWorkspaceMessages } from './task-code-workspace-i18n';

// Stored binding only locates a workspace; it never proves fresh filesystem
// identity, a Grant, native Owner consent, or execution admission.
function boundWorkspaceChoice(task: Task | undefined, project: Project | undefined, projectId: string, records: ManagedWorkspace[]): string | null | undefined {
  if (!task) return undefined;
  if (task.project_id !== projectId) return null;
  if (task.code_workspace_binding == null) return undefined;
  try {
    const checked = parseTaskWithWorkspaceBinding(task, task.id), binding = checked.code_workspace_binding;
    if (!binding || checked.state !== 'draft' || !project || project.archived || binding.state !== 'ready' || binding.receipt.project_id !== projectId || binding.receipt.spec_revision !== checked.spec_revision || binding.receipt.project_revision !== project.revision || binding.receipt.host_id !== 'local') return null;
    const matches = records.filter(record => record.id === binding.receipt.workspace_id);
    if (matches.length !== 1) return null;
    const record = matches[0];
    return record.project_id === projectId && record.state === 'ready' && record.root === binding.managed_pin?.canonical_root && record.base_revision === binding.receipt.source_pin.head ? record.id : null;
  } catch { return null; }
}

// Local render provenance only; never an approval or IPC field.
export function initialTaskSelectionCurrent(applied: string, rendered: string): boolean { return applied === rendered; }

interface Props { embedded?: boolean; language: Language; connected: boolean; projects: Project[]; tasks: Task[]; projectId: string; onProjectChange: (id: string) => void; refreshTasks: () => Promise<void>; initialTaskId?: string; fixedTaskContext?: boolean; uncertainSessions?: Set<string>; onUncertain?: (id: string) => void; sharedSendBusy?: boolean; onSendBusyChange?: (busy: boolean) => void }
export function ManagedSessions({ embedded = false, language, connected, projects, tasks, projectId, onProjectChange, refreshTasks, initialTaskId, fixedTaskContext, uncertainSessions, onUncertain, sharedSendBusy, onSendBusyChange }: Props) {
  const t = sessionMessages[language], codeText = taskCodeWorkspaceMessages[language];
  const advanced = language === 'zh' ? '高级设置' : 'Advanced settings';
  const review = language === 'zh' ? '审阅执行范围' : 'Review execution scope';
  const initialSelectionIdentity = JSON.stringify([projectId, initialTaskId ?? null]);
  const initialSelectionEpoch = useRef({ identity: initialSelectionIdentity, revision: 0 });
  if (initialSelectionEpoch.current.identity !== initialSelectionIdentity) initialSelectionEpoch.current = { identity: initialSelectionIdentity, revision: initialSelectionEpoch.current.revision + 1 };
  const initialSelectionStamp = JSON.stringify([initialSelectionEpoch.current.revision, initialSelectionIdentity]);
  const [appliedInitialSelection, setAppliedInitialSelection] = useState(initialSelectionStamp);
  const initialSelectionReady = initialTaskSelectionCurrent(appliedInitialSelection, initialSelectionStamp);
  const [connections, setConnections] = useState<NamedConnection[]>([]);
  const [sessions, setSessions] = useState<ManagedSession[]>([]);
  const [grants, setGrants] = useState<ExecutionGrant[]>([]);
  const [workspaces, setWorkspaces] = useState<ManagedWorkspace[]>([]);
  const [workspaceId, setWorkspaceId] = useState('');
  const [connectionId, setConnectionId] = useState('');
  const [taskId, setTaskId] = useState(initialTaskId ?? '');
  const [grantId, setGrantId] = useState('');
  const [sessionId, setSessionId] = useState('');
  const [attempts, setAttempts] = useState(1);
  const [concurrency, setConcurrency] = useState(1);
  const [duration, setDuration] = useState(60);
  const [acknowledged, setAcknowledged] = useState(false);
  const [busy, setBusy] = useState(false);
  const [loading, setLoading] = useState(false);
  const [scopeReady, setScopeReady] = useState(false);
  const [scopeProject, setScopeProject] = useState('');
  const [acknowledgementContext, setAcknowledgementContext] = useState('');
  const [grantContext, setGrantContext] = useState('');
  const [taskObservation, setTaskObservation] = useState<{ context: string; task: Task; preparation: CodeWorkspacePreparation | null } | null>(null);
  const [taskReadReady, setTaskReadReady] = useState(false);
  const [taskReading, setTaskReading] = useState(false);
  const taskRequest = useRef(0);
  const taskFloors = useRef(new Map<string, Task>());
  const [error, setError] = useState('');
  const [text, setText] = useState('');
  const sending = useRef(false);
  const [uncertainSend, setUncertainSend] = useState<Set<string>>(() => new Set());
  const [events, setEvents] = useState<JournalEvent[]>([]);
  const [evidenceLimited, setEvidenceLimited] = useState(false);
  const [olderOutputCursor, setOlderOutputCursor] = useState<number | null>(null);
  const [outputError, setOutputError] = useState('');
  const outputDetails = useRef<HTMLDetailsElement>(null);
  const browsingOlderOutput = useRef(false);
  const evidenceInFlight = useRef<number | null>(null);
  const [sessionFresh, setSessionFresh] = useState(false);
  const [sessionWorkspace, setSessionWorkspace] = useState<ManagedWorkspace | null>(null);
  const operationKeys = useRef(new Map<string, string>());
  const scopeRequest = useRef(0);
  const evidenceRequest = useRef(0);
  const selected = sessions.find(session => session.id === sessionId);
  const taskUncertainSend = !!selected && sessions.some(session => session.task_id === selected.task_id && (uncertainSessions ?? uncertainSend).has(session.id));
  const project = projects.find(record => record.id === projectId);
  const workspace = workspaces.find(record => record.id === workspaceId);
  const connection = connections.find(record => record.id === connectionId);
  const parentTask = tasks.find(record => record.id === taskId);
  const taskSourceContext = JSON.stringify([initialSelectionStamp, projectId, project?.revision, project?.archived, taskId, parentTask?.revision, parentTask?.spec_revision, parentTask?.state, parentTask?.code_workspace_binding ?? null]);
  const taskSourceCurrent = useRef({ context: taskSourceContext, projectId, connected }); taskSourceCurrent.current = { context: taskSourceContext, projectId, connected };
  const task = taskObservation?.context === taskSourceContext ? taskObservation.task : parentTask;
  const taskFresh = initialSelectionReady && (!taskId || connected && taskReadReady && !taskReading && taskObservation?.context === taskSourceContext);
  const taskContext = JSON.stringify([initialSelectionStamp, projectId, project?.revision, project?.archived, taskId, task?.project_id, task?.revision, task?.spec_revision, task?.state, task?.code_workspace_binding ?? null]);
  const boundChoice = taskId && !task ? null : boundWorkspaceChoice(task, project, projectId, workspaces);
  const preparation = taskObservation?.context === taskSourceContext ? taskObservation.preparation : null;
  const unboundDraft = !!taskId && task?.state === 'draft' && task.code_workspace_binding == null && !project?.archived;
  // Only the checked resolver classifies coding; project labels/goal text are
  // never authority. An unresolved draft cannot fall back to another worktree.
  const unboundManual = preparation?.state === 'needs_dataset_selection' || preparation?.state === 'needs_registered_project';
  const unboundBlocked = unboundDraft && !unboundManual;
  // A parent Task-only refresh cannot resolve the child's retained intent. Keep
  // its original component/key until that state machine completes exact recovery.
  const unresolvedPreparation = taskWorkspacePreparationUnresolved(taskId);
  const needsTaskWorkspace = !!taskId && (unresolvedPreparation || unboundDraft && taskFresh && preparation?.state === 'needs_git_workspace');
  const boundUsable = taskFresh && !unresolvedPreparation && !unboundBlocked && (boundChoice === undefined || typeof boundChoice === 'string' && boundChoice === workspaceId);
  const scopeCurrent = connected && scopeReady && scopeProject === projectId;
  const selectionContext = JSON.stringify([taskContext, workspaceId, connectionId, attempts, concurrency, duration]);
  const selectionCurrent = useRef(selectionContext); selectionCurrent.current = selectionContext;
  const scopeCurrentProps = useRef({ projectId, connected }); scopeCurrentProps.current = { projectId, connected };
  const previousTaskContext = useRef({ projectId, taskId: '', context: '' });
  const acknowledgedCurrent = scopeCurrent && boundUsable && acknowledged && acknowledgementContext === selectionContext;
  const grant = scopeCurrent && boundUsable && grantContext === selectionContext ? grants.find(record => record.id === grantId) : undefined;
  const matchingGrants = scopeCurrent && boundUsable ? grants.filter(record => record.project_id === projectId && !record.revoked && record.expires_at_ms > Date.now() && record.scope.workspace_ids.includes(workspaceId) && record.scope.connection_ids.includes(connectionId)) : [];
  const grantMatches = !!grant && matchingGrants.some(record => record.id === grant.id);
  const canGrant = scopeCurrent && boundUsable && !project?.archived && !!project && workspace?.project_id === projectId && workspace.state === 'ready' && connection?.probe_state === 'ready' && (boundChoice === undefined || connection.host_id === 'local');
  const canSession = !busy && scopeCurrent && boundUsable && grantMatches && task?.state === 'draft' && task.project_id === projectId && workspace?.project_id === projectId && workspace.state === 'ready' && !!connectionId && (boundChoice === undefined || connection?.host_id === 'local') && !project?.archived;
  const stateText = (value: string) => Object.hasOwn(t, value) ? t[value as keyof typeof t] : `${t.unknown}: ${value}`;

  function showError(e: unknown) {
    setError((e instanceof Error ? e.message : String(e)) + (e instanceof DaemonError && e.sideEffectState === 'unknown' ? ` ${t.uncertain}` : ''));
  }
  const refresh = useCallback(async () => {
    if (!connected) return;
    setLoading(true);
    try {
      const [nextConnections, nextSessions] = await Promise.all([sessionApi.connectionsList(), sessionApi.sessionsList()]);
      setConnections(nextConnections); setSessions(current => mergeSessions(current, nextSessions));
    } catch (e) { setError(e instanceof Error ? e.message : String(e)); }
    finally { setLoading(false); }
  }, [connected]);
  useEffect(() => { void refresh(); }, [refresh]);
  const refreshTask = useCallback(async () => {
    if (!initialSelectionReady || taskSourceCurrent.current.context !== taskSourceContext || taskSourceCurrent.current.connected !== connected) return;
    const request = ++taskRequest.current; setTaskReadReady(false);
    if (!taskId || !connected) { setTaskReading(false); return; }
    setTaskReading(true); setError(''); setAcknowledged(false); setGrantId(''); setGrantContext('');
    try {
      const record = parseTaskWithWorkspaceBinding(await api.taskGet(taskId), taskId);
      if (request !== taskRequest.current || taskSourceCurrent.current.context !== taskSourceContext || !taskSourceCurrent.current.connected) return;
      const floor = taskFloors.current.get(taskId), binding = record.code_workspace_binding, prior = floor?.code_workspace_binding;
      if (record.project_id !== projectId || record.revision < (parentTask?.revision ?? 0) || floor && (record.revision < floor.revision || prior && (!binding || binding.revision < prior.revision || binding.receipt.request_digest !== prior.receipt.request_digest || binding.receipt.request_key !== prior.receipt.request_key || binding.receipt.binding_id !== prior.receipt.binding_id))) throw new Error(t.scopeStale);
      let resolved: CodeWorkspacePreparation | null = null;
      if (record.state === 'draft' && record.code_workspace_binding == null && !project?.archived) {
        if (record.project_id !== 'local' && (!project || !Number.isSafeInteger(project.revision) || project.revision < 1)) throw new Error(t.scopeStale);
        const selection = { task_id: record.id, expected_task_revision: record.revision, expected_project_revision: project?.revision ?? 0, host_id: 'local' as const };
        resolved = parseCodeWorkspacePreparation(await api.workspacesResolve(selection), selection);
        if (resolved.project_id !== record.project_id || resolved.spec_revision !== record.spec_revision) throw new Error(t.scopeStale);
      }
      if (request !== taskRequest.current || taskSourceCurrent.current.context !== taskSourceContext || !taskSourceCurrent.current.connected) return;
      taskFloors.current.set(taskId, record); setTaskObservation({ context: taskSourceContext, task: record, preparation: resolved }); setTaskReadReady(true);
    } catch (e) { if (request === taskRequest.current && taskSourceCurrent.current.context === taskSourceContext) { setTaskReadReady(false); setError(e instanceof Error ? e.message : String(e)); } }
    finally { if (request === taskRequest.current && taskSourceCurrent.current.context === taskSourceContext) setTaskReading(false); }
  }, [taskSourceContext, taskId, projectId, connected, parentTask?.revision, t.scopeStale, initialSelectionReady]);
  useEffect(() => { void refreshTask(); return () => { ++taskRequest.current; }; }, [refreshTask]);
  const refreshScope = useCallback(async () => {
    if (scopeCurrentProps.current.projectId !== projectId || scopeCurrentProps.current.connected !== connected) return;
    const request = ++scopeRequest.current;
    setScopeReady(false);
    if (!projectId || !connected) { setWorkspaces([]); setGrants([]); return; }
    try {
      const [nextWorkspaces, nextGrants] = await Promise.all([api.workspacesList(projectId), sessionApi.grantsList(projectId)]);
      if (request !== scopeRequest.current || scopeCurrentProps.current.projectId !== projectId || !scopeCurrentProps.current.connected) return;
      setWorkspaces(nextWorkspaces); setGrants(nextGrants); setScopeProject(projectId); setScopeReady(true);
    } catch (e) { if (request === scopeRequest.current) setError(e instanceof Error ? e.message : String(e)); }
  }, [projectId, connected]);
  useEffect(() => { setWorkspaceId(''); setGrantId(''); setTaskId(initialTaskId ?? ''); setAcknowledged(false); setAppliedInitialSelection(initialSelectionStamp); }, [projectId, initialTaskId, initialSelectionStamp]);
  useEffect(() => { void refreshScope(); return () => { ++scopeRequest.current; }; }, [refreshScope]);
  useEffect(() => { setAcknowledged(false); setGrantId(''); }, [workspaceId, connectionId, attempts, concurrency, duration]);
  useEffect(() => {
    const previous = previousTaskContext.current, changed = previous.context !== taskContext;
    if (changed) { setAcknowledged(false); setGrantId(''); setGrantContext(''); }
    if (taskFresh && unboundBlocked) setWorkspaceId('');
    else if (boundChoice !== undefined) {
      if (!taskFresh) setWorkspaceId('');
      else if (scopeCurrent) setWorkspaceId(boundChoice ?? '');
      else if (changed) setWorkspaceId('');
    } else if (previous.projectId !== projectId || previous.taskId !== taskId && previous.taskId !== '') setWorkspaceId('');
    previousTaskContext.current = { projectId, taskId, context: taskContext };
  }, [taskContext, taskId, projectId, boundChoice, scopeCurrent, taskFresh, unboundBlocked]);


  const bindingReady = useCallback((readyTaskId: string) => {
    if (!initialSelectionReady || readyTaskId !== taskId || taskSourceCurrent.current.context !== taskSourceContext || !taskSourceCurrent.current.connected) return;
    // Notification is not evidence/authority; obtain our own current Task and
    // workspace/Grant lists before the existing bound-choice path is usable.
    void refreshTask(); void refreshScope();
  }, [initialSelectionReady, taskId, taskSourceContext, refreshTask, refreshScope]);

  const refreshEvidence = useCallback(async (session: Pick<ManagedSession, 'id' | 'task_id'>, before?: number, replace = false) => {
    if (!outputDetails.current?.open) return;
    if (!replace && (evidenceInFlight.current === evidenceRequest.current || browsingOlderOutput.current)) return;
    const request = ++evidenceRequest.current;
    evidenceInFlight.current = request;
    try {
      const page = await sessionApi.sessionsHistory(session, before);
      if (request !== evidenceRequest.current) return;
      setEvents(page.events);
      setOlderOutputCursor(page.next_cursor);
      setEvidenceLimited(before !== undefined || page.next_cursor !== null);
      setOutputError('');
    } catch (error) {
      if (request === evidenceRequest.current) setOutputError(error instanceof Error ? error.message : String(error));
    } finally {
      if (evidenceInFlight.current === request) evidenceInFlight.current = null;
    }
  }, []);
  const selectedTaskId = selected?.task_id;
  useEffect(() => {
    ++evidenceRequest.current;
    browsingOlderOutput.current = false;
    setEvents([]); setEvidenceLimited(false); setOlderOutputCursor(null); setOutputError(''); setText(''); setSessionFresh(false);
    if (sessionId && selectedTaskId && connected) void refreshEvidence({ id: sessionId, task_id: selectedTaskId });
    return () => { ++evidenceRequest.current; };
  }, [sessionId, selectedTaskId, connected, refreshEvidence]);
  useEffect(() => {
    setSessionWorkspace(null);
    if (!selected || !connected) return;
    let disposed = false;
    void api.workspacesList(selected.project_id).then(records => {
      if (!disposed) setSessionWorkspace(records.find(record => record.id === selected.workspace_id) ?? null);
    }).catch(() => { /* The ID remains visible; no path is invented. */ });
    return () => { disposed = true; };
  }, [selected?.id, selected?.project_id, selected?.workspace_id, connected]);
  useEffect(() => {
    if (!selected || !connected || !['starting', 'ready', 'running', 'cancel_requested'].includes(selected.state)) return;
    let disposed = false;
    let timer: ReturnType<typeof setTimeout>;
    async function tick() {
      try {
        const record = await sessionApi.sessionsGet(selected!.id);
        if (disposed) return;
        setSessions(current => mergeSessions(current, [record]));
        setSessionFresh(true);
        void refreshEvidence(record);
      } catch (e) { if (!disposed) { setSessionFresh(false); setError(e instanceof Error ? e.message : String(e)); } }
      if (!disposed) timer = setTimeout(() => void tick(), 1000);
    }
    void tick();
    return () => { disposed = true; clearTimeout(timer); };
  }, [selected?.id, selected?.state, connected, refreshEvidence]);

  async function mutate<T>(fingerprint: string, operation: (key: string) => Promise<T>, onSuccess: (result: T) => void) {
    if (!connected || busy) return;
    const key = operationKeys.current.get(fingerprint) ?? crypto.randomUUID();
    operationKeys.current.set(fingerprint, key);
    setBusy(true); setError('');
    try {
      const result = await operation(key);
      operationKeys.current.delete(fingerprint); onSuccess(result);
      await refresh(); await refreshScope(); await refreshTasks();
    } catch (e) { showError(e); }
    finally { setBusy(false); }
  }
  async function send(event: React.SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!selected || !sessionFresh || selected.state !== 'ready' || busy || sending.current || sharedSendBusy || !connected || !text.trim() || taskUncertainSend) return;
    sending.current = true; setBusy(true); onSendBusyChange?.(true); setError('');
    const fingerprint = JSON.stringify(['send', selected.id, selected.revision, text]);
    const key = operationKeys.current.get(fingerprint) ?? crypto.randomUUID();
    operationKeys.current.set(fingerprint, key);
    try {
      const record = await sessionApi.sessionsSend(selected, text, key);
      if (!record || !(['id','task_id','project_id','workspace_id','connection_id','grant_id'] as const).every(field => record[field] === selected[field]) || selected.native_session_id !== null && record.native_session_id !== selected.native_session_id || !Number.isSafeInteger(record.revision) || record.revision <= selected.revision) throw new Error(t.uncertain);
      operationKeys.current.delete(fingerprint);
      setText(''); setSessions(current => mergeSessions(current, [record]));
      await acknowledgeTaskMessage(record.id, key).catch(() => { /* Refresh will show the retained receipt. */ });
      browsingOlderOutput.current = false;
      void refreshEvidence(record);
    } catch (e) {
      if (e instanceof DaemonError && e.code === 'TASK_MESSAGE_DISCARDED') operationKeys.current.delete(fingerprint);
      if (!(e instanceof DaemonError) || e.code === 'OUTCOME_UNKNOWN' || !['none', 'not_started'].includes(e.sideEffectState)) { setUncertainSend(current => new Set([...current, selected.id])); onUncertain?.(selected.id); }
      showError(e);
    } finally { sending.current = false; setBusy(false); onSendBusyChange?.(false); }
  }
  const shownSessions = fixedTaskContext ? sessions.filter(record => record.task_id === initialTaskId) : sessions;
  const refreshButton = <Button disabled={!connected || busy || loading} onClick={() => { void refresh(); void refreshScope(); void refreshTask(); if (selected) { browsingOlderOutput.current = false; void refreshEvidence(selected); } }}>{t.refresh}</Button>;
  const preparingWorkspace = needsTaskWorkspace && task && <div data-testid="session-task-workspace-entry">
    <p>{codeText.executionWorkspace}</p><TaskCodeWorkspace key={`${initialSelectionStamp}:${task.id}`} task={task} language={language} connected={connected} autoOpen compact={fixedTaskContext} onBindingReady={bindingReady} />
  </div>;
  return <section className="managed-sessions" aria-label={embedded ? t.sessions : undefined} aria-labelledby={embedded ? undefined : "sessions-title"}>
    {(!embedded || !fixedTaskContext) && <div className="section-heading">{!embedded && <Title order={2} id="sessions-title" className={fixedTaskContext ? 'sr-only' : undefined}>{t.sessions}</Title>}{!fixedTaskContext && refreshButton}</div>}
    {fixedTaskContext && <p>{projects.find(project => project.id === projectId)?.name ?? messages[language].localDrafts}</p>}
    {error && <div className="error" role="alert"><strong>{t.error}</strong><p>{error}</p></div>}
    {!connected && <p>{t.unavailable}</p>}
    {(loading || taskReading) && <p role="status">{t.loading}</p>}
    {taskId && !taskFresh && <p className="hint">{t.taskWorkspaceReadRequired}</p>}
    {!connections.length && <p>{t.noConnection}</p>}
    {fixedTaskContext && preparingWorkspace}
    <Fieldset disabled={busy || !connected} className="session-scope"><legend>{t.grantTitle}</legend>
      {!(fixedTaskContext && initialTaskId) && <>
        <label htmlFor="session-project">{t.project}</label><Select id="session-project" value={projectId} onChange={selectedValue => onProjectChange(selectedValue)}><SelectOption value="">{t.choose}</SelectOption>{projects.filter(record => !record.archived).map(record => <SelectOption key={record.id} value={record.id}>{record.name}</SelectOption>)}</Select>
      <label htmlFor="session-task">{t.task}</label><Select id="session-task" value={taskId} onChange={selectedValue => setTaskId(selectedValue)}><SelectOption value="">{t.choose}</SelectOption>{tasks.filter(record => record.project_id === projectId).map(record => <SelectOption key={record.id} value={record.id} disabled={record.state !== 'draft'}>{record.goal} ({record.state})</SelectOption>)}</Select>
      </>}
      <label htmlFor="session-workspace">{t.workspace}</label><Select id="session-workspace" value={workspaceId} disabled={!initialSelectionReady || !scopeCurrent || unresolvedPreparation || unboundBlocked || boundChoice !== undefined} onChange={selectedValue => { if (!taskWorkspacePreparationUnresolved(taskId) && boundChoice === undefined) setWorkspaceId(selectedValue); }}><SelectOption value="">{t.choose}</SelectOption>{workspaces.filter(record => record.project_id === projectId).map(record => <SelectOption key={record.id} value={record.id} disabled={record.state !== 'ready'}>{fixedTaskContext ? (record.root.split('/').filter(Boolean).at(-1) ?? record.id) : record.root} ({record.state})</SelectOption>)}</Select>
      <label htmlFor="session-connection">{t.connection}</label><Select id="session-connection" value={connectionId} onChange={selectedValue => setConnectionId(selectedValue)}><SelectOption value="">{t.choose}</SelectOption>{connections.map(record => <SelectOption key={record.id} value={record.id} disabled={record.probe_state !== 'ready'}>{record.name} ({record.probe_state})</SelectOption>)}</Select>
    </Fieldset>
    <Disclosure><DisclosureLabel>{advanced}</DisclosureLabel>
      <Fieldset disabled={busy || !connected} className="session-scope">
      <label htmlFor="grant-attempts">{t.attempts}</label><Input id="grant-attempts" type="number" min={1} max={100} value={attempts} onChange={event => setAttempts(Number(event.target.value))} />
      <label htmlFor="grant-concurrency">{t.concurrency}</label><Input id="grant-concurrency" type="number" min={1} max={attempts} value={concurrency} onChange={event => setConcurrency(Number(event.target.value))} />
      <label htmlFor="grant-duration">{t.duration}</label><Input id="grant-duration" type="number" min={1} max={3600} value={duration} onChange={event => setDuration(Number(event.target.value))} />
      </Fieldset>
      {fixedTaskContext && refreshButton}
    </Disclosure>
    {task?.code_workspace_binding != null && <p className="hint" role="status">{boundChoice === null || !taskFresh || !scopeCurrent ? t.taskWorkspaceUnavailable : t.taskWorkspaceLocated}{!fixedTaskContext && <> {t.taskWorkspaceNotAuthority}</>}</p>}
    {!fixedTaskContext && preparingWorkspace}
    {unboundDraft && !taskFresh && <p className="hint">{taskReading ? codeText.executionChecking : codeText.executionRetry}</p>}
    {!canGrant && !preparingWorkspace && !loading && !taskReading && <p className="hint">{t.grantUnavailable}</p>}
    <Disclosure data-testid="session-scope-review" open={fixedTaskContext ? undefined : true}>
      <DisclosureLabel>{review}</DisclosureLabel>
    <dl><dt>{t.recipient}</dt><dd>{connection ? `${connection.name} · ${connection.provider} · ${connection.identity_ref} (${connection.identity_status})` : t.choose}</dd><dt>{t.writable}</dt><dd>{workspace?.root ?? t.choose}</dd><dt>{t.host}</dt><dd>{connection?.host_id ?? t.unknown}</dd></dl>
    <p>{t.nativeConfirmation} {t.advisory}</p>
    <label className="acknowledgement"><Input type="checkbox" checked={acknowledgedCurrent} disabled={busy || !canGrant} onChange={event => { setAcknowledged(event.target.checked); setAcknowledgementContext(selectionContext); }} />{t.acknowledgement}</label>
    <Button disabled={busy || !canGrant || !acknowledgedCurrent || !Number.isSafeInteger(attempts) || attempts < 1 || !Number.isSafeInteger(concurrency) || concurrency < 1 || concurrency > attempts || !Number.isSafeInteger(duration) || duration < 1 || duration > 3600} onClick={() => {
      if (taskWorkspacePreparationUnresolved(taskId) || !canGrant || !acknowledgedCurrent || selectionCurrent.current !== selectionContext) return;
      const scope = { project_id: projectId, workspace_id: workspaceId, connection_id: connectionId, max_attempts: attempts, max_concurrency: concurrency, max_duration_ms: duration * 1000 };
      void mutate(JSON.stringify(['grant', scope]), key => sessionApi.grantsCreate(scope, key), record => { if (selectionCurrent.current !== selectionContext || record.project_id !== projectId) return; setGrants(current => [...current, record]); setGrantId(record.id); setGrantContext(selectionContext); setAcknowledged(false); });
    }}>{t.grant}</Button>
    </Disclosure>
    {(!fixedTaskContext || matchingGrants.length > 0 || grant) && <div className="session-start"><label htmlFor="session-grant">{t.grantSelect}</label><Select id="session-grant" disabled={busy || !scopeCurrent || !boundUsable} value={grant?.id ?? ''} onChange={selectedValue => { setGrantId(selectedValue); setGrantContext(selectionContext); }}><SelectOption value="">{t.choose}</SelectOption>{matchingGrants.map(record => <SelectOption key={record.id} value={record.id}>{t.active} · {new Date(record.expires_at_ms).toLocaleString()}</SelectOption>)}</Select>
      {grant && <><p role="status">{grant.revoked ? t.revoked : grant.expires_at_ms <= Date.now() ? t.expired : t.active}</p><dl><dt>{t.expiry}</dt><dd>{new Date(grant.expires_at_ms).toISOString()}</dd><dt>{t.attempts}</dt><dd>{grant.scope.max_attempts}</dd><dt>{t.concurrency}</dt><dd>{grant.scope.max_concurrency}</dd><dt>{t.duration}</dt><dd>{grant.scope.max_duration_ms / 1000}</dd><dt>{t.networkScope}</dt><dd>{grant.scope.network.mode}</dd></dl><Disclosure><DisclosureLabel>{t.enforcement}</DisclosureLabel><pre>{JSON.stringify(grant.enforcement, null, 2)}</pre></Disclosure><p className="hint">{t.advisory}</p><Button disabled={busy || grant.revoked || !connected} onClick={() => void mutate(JSON.stringify(['revoke', grant.id, grant.revision]), key => sessionApi.grantsRevoke(grant, key), record => setGrants(current => current.map(existing => existing.id === record.id ? record : existing)))}>{t.revoke}</Button></>}
      {typeof boundChoice === 'string' && <Button type="button" className="primary" disabled={!canSession} onClick={() => {
        if (!task || !canSession || taskWorkspacePreparationUnresolved(taskId) || selectionCurrent.current !== selectionContext) return;
        void mutate(JSON.stringify(['task-start', task.id, task.revision, workspaceId, connectionId, grantId]),
          async () => {
            const receipt = await sessionApi.tasksStart(task.id, task.revision, workspaceId, connectionId, grantId);
            if (task.spec_revision !== undefined && receipt.spec_revision !== task.spec_revision) throw new Error(t.uncertain);
            return receipt;
          },
          receipt => setSessionId(receipt.session_id));
      }}>{language === 'zh' ? '启动任务并发送目标' : 'Start task and send goal'}</Button>}
      {(!fixedTaskContext || typeof boundChoice !== 'string') && <Button title={t.startHelp} disabled={!canSession} onClick={() => {
        if (!taskWorkspacePreparationUnresolved(taskId) && canSession && task && selectionCurrent.current === selectionContext) void mutate(JSON.stringify(['session', task.id, task.revision, workspaceId, connectionId, grantId]), key => sessionApi.sessionsCreate(task.id, task.revision, workspaceId, connectionId, grantId, key), record => { setSessions(current => mergeSessions(current, [record])); setSessionId(record.id); });
      }}>{t.newSession}</Button>}{!grantMatches && <p className="hint">{t.sessionUnavailable}</p>}
    </div>}
    {(!fixedTaskContext || shownSessions.length > 0) && <div className="workspace"><section>{!shownSessions.length && <p>{t.emptySessions}</p>}<ul className="task-list">{shownSessions.map(record => <li key={record.id}><Button disabled={busy} aria-label={`${connections.find(item => item.id === record.connection_id)?.name ?? record.connection_id} · ${stateText(record.state)} · ${record.id}`} aria-pressed={sessionId === record.id} onClick={() => setSessionId(record.id)}><strong>{connections.find(item => item.id === record.connection_id)?.name ?? record.connection_id}</strong><span>{stateText(record.state)}</span></Button></li>)}</ul></section>
      <section className="inspector">{selected ? <><p role="status">{stateText(selected.state)}{selected.turn_state ? ` · ${stateText(selected.turn_state)}` : ''}{!sessionFresh && !['stopped', 'failed', 'outcome_unknown'].includes(selected.state) ? ` · ${t.stale}` : ''}</p><Disclosure><DisclosureLabel>{advanced}</DisclosureLabel><dl><dt>{t.task}</dt><dd>{selected.task_id}</dd><dt>{t.connection}</dt><dd>{selected.connection_id}</dd><dt>{t.recipient}</dt><dd>{connections.find(record => record.id === selected.connection_id)?.name ?? selected.connection_id}</dd><dt>{t.workspace}</dt><dd>{selected.workspace_id}</dd><dt>{t.writable}</dt><dd>{sessionWorkspace?.root ?? t.unknown}</dd><dt>{t.grantSelect}</dt><dd>{selected.grant_id}</dd><dt>{t.lastObserved}</dt><dd>{selected.updated_at}</dd></dl></Disclosure>{selected.last_error && <p>{selected.last_error}</p>}
        <Form onSubmit={send}><label htmlFor="session-message">{t.message}</label><Textarea id="session-message" value={text} onChange={event => setText(event.target.value)} disabled={busy || sharedSendBusy || !connected || !sessionFresh || selected.state !== 'ready' || taskUncertainSend} maxLength={16384} rows={4} /><p className="hint">{t.promptHelp}</p><Button disabled={busy || sharedSendBusy || !connected || !sessionFresh || selected.state !== 'ready' || !text.trim() || taskUncertainSend}>{t.send}</Button></Form>
        {taskUncertainSend && <div className="error"><p>{t.uncertain}</p><Button disabled={busy} onClick={() => { setText(''); /* Discarding text is not proof that an uncertain send did not execute. */ }}>{t.clearUncertain}</Button></div>}
        <Button disabled={busy || !connected || !['starting', 'ready', 'running'].includes(selected.state)} onClick={() => void mutate(JSON.stringify(['cancel', selected.id, selected.revision]), key => sessionApi.sessionsCancel(selected, key), record => setSessions(current => mergeSessions(current, [record])))}>{t.cancel}</Button><p className="hint">{t.cancelHelp}</p><p className="hint">{t.resumeUnsupported}</p>
        <Disclosure ref={outputDetails} onToggle={event => {
          if (!event.currentTarget.open) { ++evidenceRequest.current; return; }
          if (connected && !browsingOlderOutput.current) void refreshEvidence(selected);
        }}><DisclosureLabel>{t.outputTitle}</DisclosureLabel>{outputError && <p role="alert">{outputError}</p>}
          {olderOutputCursor !== null && <Button type="button" disabled={!connected || busy} onClick={() => {
            browsingOlderOutput.current = true; void refreshEvidence(selected, olderOutputCursor, true);
          }}>{language === 'zh' ? '更早的会话记录' : 'Earlier session output'}</Button>}
          {browsingOlderOutput.current && <Button type="button" disabled={!connected || busy} onClick={() => {
            browsingOlderOutput.current = false; void refreshEvidence(selected, undefined, true);
          }}>{language === 'zh' ? '最新的会话记录' : 'Latest session output'}</Button>}{!events.length && <p>{evidenceLimited ? t.partialEvents : t.noEvents}</p>}<ol className="session-events">{events.map(event => <li key={event.event_id}>{sessionEventText(event) && <p className="message-text"><strong>{event.kind === 'session.message_queued' ? t.queuedMessage : t.agentMessage}</strong><br />{sessionEventText(event)}</p>}<Disclosure><DisclosureLabel>{event.kind} · {event.occurred_at}</DisclosureLabel><pre>{JSON.stringify(event.payload, null, 2)}</pre></Disclosure></li>)}</ol></Disclosure>
      </> : <p>{t.selected}</p>}</section></div>}
  </section>;
}
export function mergeSessions(current: ManagedSession[], incoming: ManagedSession[]): ManagedSession[] {
  const records = new Map(current.map(record => [record.id, record]));
  for (const record of incoming) {
    if ((records.get(record.id)?.revision ?? -1) <= record.revision) records.set(record.id, record);
  }
  return [...records.values()];
}
export function sessionEventText(event: JournalEvent): string | null {
  if (!event.payload || typeof event.payload !== 'object') return null;
  const payload = event.payload as Record<string, unknown>;
  if (event.kind === 'session.message_queued' && typeof payload.text === 'string') return payload.text;
  if (event.kind !== 'session.update' || !payload.update || typeof payload.update !== 'object') return null;
  const kind = (payload.update as Record<string, unknown>).kind;
  if (!kind || typeof kind !== 'object') return null;
  const content = kind as Record<string, unknown>;
  return content.kind === 'agent_text' && typeof content.text === 'string' ? content.text : null;
}
