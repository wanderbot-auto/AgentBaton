import { Button, Code, Disclosure, DisclosureLabel, Fieldset, Form, Input, Select, SelectOption, Table, Textarea, Title } from './ui';
import { useCallback, useEffect, useRef, useState, type FormEvent } from 'react';
import { DaemonError, type Task } from './api';
import type { Language } from './i18n';
import type { ManagedSession } from './session-api';
import { ArtifactSelectionError, maxArtifactMiB, parseValidationSelection, validationApi, type ArtifactEvidence, type ValidationPolicy, type ValidationRecord, type ValidationSelection } from './validation-api';
import { validationMessages } from './validation-i18n';

type FormState = { sessionId: string; inputs: string; outputs: string; cap: string };
type Pending = { kind: 'approve' | 'run' | 'revoke'; key: string; uncertain: boolean; refreshed: boolean; form: FormState; selection?: ValidationSelection; policyId?: string; revision?: number };
// Unresolved intent survives tab/task navigation in this UI process. This is not
// a durable outbox or a claim that unknown outcomes survive application restart.
const pendingRequests = new Map<string, Pending>();
const artifactStates = new Set(['passed', 'missing', 'unsafe_or_unreadable', 'too_large', 'digest_mismatch']);
function uncertain(error: unknown) { return !(error instanceof DaemonError) || error.code === 'OUTCOME_UNKNOWN' || !['none', 'not_started'].includes(error.sideEffectState); }
function usableRevision(policy: ValidationPolicy) { return Number.isSafeInteger(policy.revision) && policy.revision >= 1; }
export interface ArtifactValidationProps { task: Task; sessions: ManagedSession[]; language: Language; connected: boolean }

export function ArtifactValidation({ task, sessions, language, connected }: ArtifactValidationProps) {
  const t = validationMessages[language], saved = pendingRequests.get(task.id);
  const eligible = sessions.filter(session => session.task_id === task.id && !!task.project_id && session.project_id === task.project_id && ['stopped', 'failed'].includes(session.state));
  const [form, setForm] = useState<FormState>(() => saved?.form ?? { sessionId: eligible[0]?.id ?? '', inputs: '', outputs: '', cap: '8' });
  const [policies, setPolicies] = useState<ValidationPolicy[]>([]), [records, setRecords] = useState<ValidationRecord[]>([]);
  const [pending, setPending] = useState<Pending | null>(saved ?? null);
  const [busy, setBusy] = useState(false), [loading, setLoading] = useState(false), [error, setError] = useState('');
  const sequence = useRef(0), mounted = useRef(true);
  useEffect(() => { mounted.current = true; return () => { mounted.current = false; ++sequence.current; }; }, []);
  useEffect(() => { if (!form.sessionId && eligible.length && !pending) setForm(previous => ({ ...previous, sessionId: eligible[0].id })); }, [eligible, form.sessionId, pending]);
  const policyInScope = useCallback((policy: ValidationPolicy) => !!policy && policy.task_id === task.id && policy.project_id === task.project_id && policy.contract?.subject?.task_id === task.id && policy.scope === 'artifact_integrity_only' && Array.isArray(policy.contract.inputs) && Array.isArray(policy.contract.outputs), [task.id, task.project_id]);
  const recordInScope = useCallback((record: ValidationRecord) => !!record && record.task_id === task.id && record.evidence?.subject?.task_id === task.id && record.scope === 'artifact_integrity_only' && record.correctness === 'not_established' && record.task_acceptance === 'not_established' && record.integration_authorized === false && Array.isArray(record.evidence.inputs) && Array.isArray(record.evidence.outputs) && (record.state !== 'integrity_passed' || record.evidence.passed === true), [task.id]);
  const refresh = useCallback(async () => {
    // A retry requires the latest reconciliation to succeed. An earlier good
    // read must not authorize replay after a later failed or foreign-scope read.
    const previous = pendingRequests.get(task.id);
    if (previous) { const blocked = { ...previous, refreshed: false }; pendingRequests.set(task.id, blocked); setPending(blocked); }
    if (!connected) { setError(t.disconnected); return; }
    const request = ++sequence.current; setLoading(true);
    const [p, r] = await Promise.allSettled([validationApi.policiesList(task.id), validationApi.recordsList(task.id)]);
    if (!mounted.current || request !== sequence.current) return;
    let problem = '';
    if (p.status === 'fulfilled') { if (!Array.isArray(p.value) || p.value.some(policy => !policyInScope(policy))) problem = t.scopeMismatch; else setPolicies(p.value); }
    else problem = p.reason instanceof Error ? p.reason.message : t.localError;
    if (r.status === 'fulfilled') { if (!Array.isArray(r.value) || r.value.some(record => !recordInScope(record))) problem = t.scopeMismatch; else setRecords(r.value); }
    else problem ||= r.reason instanceof Error ? r.reason.message : t.localError;
    const unresolved = pendingRequests.get(task.id);
    if (!problem && unresolved) {
      const revoked = unresolved.kind === 'revoke' && p.status === 'fulfilled' && p.value.some(policy => policy.id === unresolved.policyId && policy.revoked);
      if (revoked) { pendingRequests.delete(task.id); setPending(null); }
      else { const next = { ...unresolved, refreshed: true }; pendingRequests.set(task.id, next); setPending(next); }
    } else if (!unresolved) setPending(null);
    setError(problem); setLoading(false);
  }, [connected, policyInScope, recordInScope, task.id, t.disconnected, t.localError, t.scopeMismatch]);
  useEffect(() => { void refresh(); }, [refresh]);
  const canRetry = (kind: Pending['kind'], policyId?: string) => !!pending && pending.kind === kind && pending.uncertain && pending.refreshed && (!policyId || pending.policyId === policyId);
  function clear(operation: Pending) { if (pendingRequests.get(task.id)?.key === operation.key) pendingRequests.delete(task.id); if (mounted.current) setPending(null); }
  async function perform<T>(operation: Pending, action: () => Promise<T>, apply: (value: T) => void) {
    if (!pendingRequests.has(task.id) && pendingRequests.size >= 32) { setError(t.pendingLimit); return; }
    const next = { ...operation, uncertain: false, refreshed: false }; pendingRequests.set(task.id, next); setPending(next); setBusy(true); setError('');
    try { const result = await action(); apply(result); ++sequence.current; if (mounted.current) setLoading(false); clear(operation); }
    catch (failure) {
      if (uncertain(failure)) { const unknown = { ...operation, uncertain: true, refreshed: false }; pendingRequests.set(task.id, unknown); if (mounted.current) { setPending(unknown); setError(t.unknown); } }
      else { clear(operation); if (mounted.current) setError(`${failure instanceof DaemonError && failure.code === 'PERMISSION_DENIED' ? t.denied : t.localError} ${failure instanceof Error ? failure.message : ''}`); }
    } finally { if (mounted.current) setBusy(false); }
  }
  function operation(kind: Pending['kind']): Pending { return { kind, key: crypto.randomUUID(), uncertain: false, refreshed: false, form: { ...form } }; }
  async function approve(event: FormEvent) {
    event.preventDefault(); if (!connected || busy || loading || (pending && !canRetry('approve'))) return;
    let next: Pending;
    try {
      if (canRetry('approve')) next = pending!;
      else { if (!eligible.some(session => session.id === form.sessionId)) throw new ArtifactSelectionError('empty'); next = { ...operation('approve'), selection: parseValidationSelection(form.sessionId, form.inputs, form.outputs, Number(form.cap)) }; }
    } catch (failure) { setError(failure instanceof ArtifactSelectionError ? t[failure.reason] : t.localError); return; }
    if (!next.selection) return;
    await perform(next, () => validationApi.policiesApprove(next.selection!, next.key), policy => {
      if (!policyInScope(policy) || policy.session_id !== next.selection!.session_id) throw new Error(t.scopeMismatch);
      if (mounted.current) setPolicies(previous => [policy, ...previous.filter(record => record.id !== policy.id)]);
    });
  }
  async function run(policy: ValidationPolicy) {
    if (!connected || busy || loading || policy.revoked || !usableRevision(policy) || !eligible.some(session => session.id === policy.session_id) || (pending && !canRetry('run', policy.id))) return;
    const next = canRetry('run', policy.id) ? pending! : { ...operation('run'), policyId: policy.id, revision: policy.revision };
    await perform(next, () => validationApi.run(policy.id, next.revision!, next.key), record => {
      if (!recordInScope(record) || record.policy_id !== policy.id) throw new Error(t.scopeMismatch);
      if (mounted.current) setRecords(previous => [record, ...previous.filter(existing => existing.id !== record.id)]);
    });
  }
  async function revoke(policy: ValidationPolicy) {
    if (!connected || busy || loading || policy.revoked || !usableRevision(policy) || (pending && !canRetry('revoke', policy.id))) return;
    const next = canRetry('revoke', policy.id) ? pending! : { ...operation('revoke'), policyId: policy.id, revision: policy.revision };
    await perform(next, () => validationApi.revoke(policy.id, next.revision!), updated => {
      if (!policyInScope(updated) || updated.id !== policy.id || !updated.revoked) throw new Error(t.scopeMismatch);
      if (mounted.current) setPolicies(previous => previous.map(record => record.id === policy.id ? updated : record));
    });
  }
  const disabled = !connected || busy || loading;
  const zh = language === 'zh';
  const latest = [...new Map([...records].sort((a,b) => a.created_at.localeCompare(b.created_at)).map(record => [record.policy_id, record])).values()]
    .sort((a,b) => b.created_at.localeCompare(a.created_at));
  const fileState = (state: string) => artifactStates.has(state) ? t[state as keyof typeof t] : t.unknownState;

  return <section className="artifact-validation" aria-busy={busy || loading} aria-labelledby={`integrity-heading-${task.id}`}>
    <div className="section-heading"><Title order={2} id={`integrity-heading-${task.id}`}>{t.title}</Title><Button type="button" onClick={() => void refresh()} disabled={!connected || busy || loading}>{t.refresh}</Button></div>
    {error && <p role="alert" className="error">{error}</p>}{pending && !pending.uncertain && <p role="status">{t.waiting}</p>}{pending?.uncertain && <p role="status">{t.unknown}{!pending.refreshed ? ` ${t.refreshFirst}` : ''}</p>}
    {!loading && !latest.length && <p>{t.noRecords}</p>}
    <div className="artifact-results">{latest.map(record => {
      const policy = policies.find(row => row.id === record.policy_id);
      const failed = record.state === 'failed';
      const failedFiles = [...record.evidence.inputs, ...record.evidence.outputs].filter(item => item.state !== 'passed');
      return <article key={record.id}>
        <p className={failed ? 'artifact-failed' : undefined}>{failed ? t.failed : record.state === 'integrity_passed' ? t.checkPassed : t.unknownState}</p>
        <ul>{(failed ? failedFiles : record.evidence.outputs).map(item => <li key={item.artifact_id}>
          <Code>{item.relative_path}</Code>{' · '}{fileState(item.state)}
          {item.expected_sha256 && item.observed_sha256 && item.expected_sha256 !== item.observed_sha256 &&
            <small className="hash-difference"><Code>{item.expected_sha256.slice(0, 10)}… → {item.observed_sha256.slice(0, 10)}…</Code></small>}
        </li>)}</ul>
        {failed && policy && <Button type="button" disabled={disabled || policy.revoked || (task.spec_revision !== undefined && policy.contract.subject.spec_revision !== task.spec_revision) || !usableRevision(policy) || !eligible.some(session => session.id === policy.session_id) || (!!pending && !canRetry('run', policy.id))}
          onClick={() => void run(policy)}>{canRetry('run', policy.id) ? t.retryRun : zh ? '重新检查' : 'Check again'}</Button>}
        <Disclosure className="integrity-record"><DisclosureLabel>{t.details}</DisclosureLabel>
          <Receipt record={record} language={language} />
        </Disclosure>
      </article>;
    })}</div>
    <Disclosure className="secondary-section"><DisclosureLabel>{zh ? '文件检查策略与历史' : 'File-check policies and history'}</DisclosureLabel>
    <p className="integrity-warning">{t.warning}</p><p className="hint">{t.localOnly}</p>
    <Disclosure className="integrity-policy-form"><DisclosureLabel>{t.form}</DisclosureLabel>{!eligible.length && <p>{t.noSession}</p>}
      <Form onSubmit={event => void approve(event)}><Fieldset disabled={disabled || !!pending}><legend className="sr-only">{t.form}</legend>
        <label htmlFor={`integrity-session-${task.id}`}>{t.session}</label><Select id={`integrity-session-${task.id}`} value={form.sessionId} onChange={selectedValue => setForm(previous => ({ ...previous, sessionId: selectedValue }))}><SelectOption value="">{t.chooseSession}</SelectOption>{form.sessionId && !eligible.some(session => session.id === form.sessionId) && <SelectOption value={form.sessionId} disabled>{t.sessionUnavailable}</SelectOption>}{eligible.map(session => <SelectOption key={session.id} value={session.id}>{session.id} · {session.state === 'failed' ? t.failedSession : t.stoppedSession}</SelectOption>)}</Select><p className="hint">{t.sessionHint}</p>
        <label htmlFor={`integrity-outputs-${task.id}`}>{t.outputs}</label><Textarea id={`integrity-outputs-${task.id}`} value={form.outputs} maxLength={8192} rows={3} onChange={event => setForm(previous => ({ ...previous, outputs: event.target.value }))} aria-describedby={`integrity-output-hint-${task.id}`} /><p id={`integrity-output-hint-${task.id}`} className="hint">{t.outputsHint}</p>
        <Disclosure><DisclosureLabel>{t.inputs}</DisclosureLabel><label className="sr-only" htmlFor={`integrity-inputs-${task.id}`}>{t.inputs}</label><Textarea id={`integrity-inputs-${task.id}`} value={form.inputs} maxLength={8192} rows={2} onChange={event => setForm(previous => ({ ...previous, inputs: event.target.value }))} /><p className="hint">{t.inputsHint}</p></Disclosure>
        <label htmlFor={`integrity-cap-${task.id}`}>{t.cap}</label><Input id={`integrity-cap-${task.id}`} type="number" min={1} max={maxArtifactMiB} step={1} value={form.cap} onChange={event => setForm(previous => ({ ...previous, cap: event.target.value }))} /><p className="hint">{t.bounds}</p>
      </Fieldset><Button type="submit" disabled={disabled || !eligible.some(session => session.id === form.sessionId) || !form.outputs.trim() || (!!pending && !canRetry('approve'))}>{canRetry('approve') ? t.approveAgain : t.approve}</Button></Form>
    </Disclosure>
    {!!policies.length && <section aria-label={t.policies} className="integrity-policies"><Title order={3}>{t.policies}</Title>{policies.map(policy => {
      const stale = task.spec_revision !== undefined && policy.contract.subject.spec_revision !== task.spec_revision;
      const stoppedSession = eligible.some(session => session.id === policy.session_id);
      return <Disclosure key={policy.id} className="integrity-policy"><DisclosureLabel>{policy.revoked ? t.revoked : t.approved} · <time dateTime={policy.created_at}>{policy.created_at}</time></DisclosureLabel><p>{t.policy}: <Code>{policy.id}</Code></p><p>{t.session}: <Code>{policy.session_id}</Code></p><p>{t.workspace}: <Code>{policy.workspace_id}</Code></p><Disclosure><DisclosureLabel>{t.policyDetails}</DisclosureLabel>{policy.contract.outputs.map(item => <p key={item.requirement.artifact_id}><Code>{item.canonical_root}/{item.requirement.relative_path}</Code> · {item.requirement.max_bytes} {t.bytes}</p>)}</Disclosure>{stale && <p>{t.stalePolicy}</p>}{!stoppedSession && !policy.revoked && <p>{t.noSession}</p>}<div className="integrity-actions"><Button type="button" onClick={() => void run(policy)} disabled={disabled || policy.revoked || stale || !stoppedSession || !usableRevision(policy) || (!!pending && !canRetry('run', policy.id))}>{canRetry('run', policy.id) ? t.retryRun : t.run}</Button><Button type="button" onClick={() => void revoke(policy)} disabled={disabled || policy.revoked || !usableRevision(policy) || (!!pending && !canRetry('revoke', policy.id))}>{t.revoke}</Button></div></Disclosure>;
    })}</section>}
    {!loading && !policies.length && <p className="hint">{t.noPolicies}</p>}
    {records.filter(record => !latest.some(row => row.id === record.id)).map(record => <Disclosure key={record.id}>
      <DisclosureLabel>{record.state === 'integrity_passed' ? t.checkPassed : record.state === 'failed' ? t.failed : t.unknownState} · <time dateTime={record.created_at}>{record.created_at}</time></DisclosureLabel>
      <Receipt record={record} language={language} />
    </Disclosure>)}
    </Disclosure>
  </section>;
}
function Receipt({ record, language }: { record: ValidationRecord; language: Language }) {
  const t = validationMessages[language];
  return <><p>{t.correctness}</p><p>{t.acceptance}</p><dl><dt>{t.digestLabel}</dt><dd><Code>{record.evidence.digest}</Code></dd><dt>{t.validator}</dt><dd><Code>{record.evidence.validator_id}</Code></dd><dt>{t.attempt}</dt><dd><Code>{record.evidence.subject.attempt_id}</Code></dd><dt>{t.spec}</dt><dd>{record.evidence.subject.spec_revision}</dd><dt>{t.inputRevision}</dt><dd><Code>{record.evidence.subject.input_revision}</Code></dd><dt>{t.policy}</dt><dd><Code>{record.policy_id}</Code></dd></dl><EvidenceTable title={t.inputsLabel} records={record.evidence.inputs} language={language} /><EvidenceTable title={t.outputsLabel} records={record.evidence.outputs} language={language} /></>;
}
function EvidenceTable({ title, records, language }: { title: string; records: ArtifactEvidence[]; language: Language }) {
  const t = validationMessages[language]; if (!records.length) return null;
  return <div className="integrity-table-scroll"><Table><caption>{title}</caption><Table.Thead><Table.Tr><Table.Th scope="col">{t.pathColumn}</Table.Th><Table.Th scope="col">{t.observed}</Table.Th><Table.Th scope="col">{t.bytes}</Table.Th><Table.Th scope="col">{t.state}</Table.Th></Table.Tr></Table.Thead><Table.Tbody>{records.map(record => <Table.Tr key={record.artifact_id}><Table.Th scope="row"><Code>{record.relative_path}</Code>{record.expected_sha256 && <Disclosure><DisclosureLabel>{t.expected}</DisclosureLabel><Code>{record.expected_sha256}</Code></Disclosure>}</Table.Th><Table.Td><Code>{record.observed_sha256 ?? t.notObserved}</Code></Table.Td><Table.Td>{record.size ?? t.notObserved}</Table.Td><Table.Td>{artifactStates.has(record.state) ? t[record.state as keyof typeof t] : `${t.unknownState}: ${record.state}`}</Table.Td></Table.Tr>)}</Table.Tbody></Table></div>;
}
