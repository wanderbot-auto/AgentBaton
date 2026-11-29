import { Code, Disclosure, DisclosureLabel, Title } from './ui';
import type { Task } from './api';
import type { Language } from './i18n';
import type { GraphArtifactReference,GraphRunDetails,GraphEvidenceContext } from './goal-graph-types';
import { graphTaskAcceptanceMatchesTask } from './goal-graph-guards';
import { graphGraphLabel } from './goal-graph-labels';
import { goalGraphMessages } from './goal-graph-i18n';
import './goal-graph.css';
export function GoalGraphArtifact({value,language}:{value:GraphArtifactReference;language:Language}){
  const t=goalGraphMessages[language];
  return <dl className="goal-graph-facts"><dt>{t.artifact}</dt><dd>{value.artifact_id}</dd><dt>{t.digest}</dt><dd><Code>{value.sha256}</Code></dd><dt>{t.bytes}</dt><dd>{value.bytes}</dd><dt>{t.root}</dt><dd>{value.root.canonical_root}</dd><dt>{t.details}</dt><dd>{value.relative_path}</dd><dt>{t.attempt}</dt><dd>{value.producer_attempt_id}</dd></dl>;
}
// Read-only presentation. Shape/freshness/action gates live at the caller;
// no artifact path is opened or sent back as authority from this component.
export function GoalGraphExecutionHistory({view,language,task,scope}:{view:GraphRunDetails;language:Language;task?:Task;scope?:GraphEvidenceContext}){
  const t=goalGraphMessages[language],count=(value:number|null)=>value===null?t.notMeasured:String(value);
  const accepted=view.graph_contract_version===1&&view.task_accepted===true&&view.run.task_accepted===true&&view.run.state==='accepted'&&!!task&&!!scope&&graphTaskAcceptanceMatchesTask(view.task_acceptance,task,scope,view);
  const activeNodes = view.nodes.filter(record => record.plan_revision === view.run.plan_revision);
  const results = accepted ? view.task_acceptance!.artifact_refs
    : view.candidates.filter(candidate => candidate.plan_revision === view.run.plan_revision).flatMap(candidate => candidate.artifacts);
  const blockers = activeNodes.filter(record => record.blocked_reason || ['blocked', 'failed', 'outcome_unknown'].includes(record.state));
  const phase = accepted ? t.accepted : view.run.state === 'accepted' ? t.acceptancePending : graphGraphLabel(view.run.state, language);
  const noReason = language === 'zh' ? '当前记录尚未提供阻塞原因。' : 'No blocking reason is recorded.';
  return <section data-testid="goal-graph-history" data-run-id={view.run.id} className="goal-graph-history" aria-label={t.history}>
    <p role="status">{phase}</p>
    {view.run.state === 'blocked' && !blockers.length && <p>{noReason}</p>}
    {blockers.length > 0 && <ul data-testid="goal-graph-blockers">{blockers.map(record => <li key={record.node.id}>
      {record.node.goal} · {record.blocked_reason ?? graphGraphLabel(record.state, language)}
    </li>)}</ul>}
    {results.length > 0 && <ul data-testid="goal-graph-current-artifacts" aria-label={accepted ? t.artifact : t.candidate}>{results.map(artifact =>
      <li key={`${artifact.candidate_id}:${artifact.artifact_id}`}><Code>{artifact.relative_path}</Code></li>
    )}</ul>}
    <Disclosure data-testid="goal-graph-evidence"><DisclosureLabel>{t.history}</DisclosureLabel>
    <p>{t.noAccept}</p>
    <dl className="goal-graph-facts"><dt>{t.plan}</dt><dd>{view.run.plan_revision}</dd><dt>{t.revision}</dt><dd>{view.run.revision}</dd><dt>{t.ledger}</dt><dd>{view.ledger_revision}</dd></dl>
    <ol className="goal-graph-nodes">{view.nodes.map(record=><li data-testid="goal-graph-node" data-node-id={record.node.id} data-plan-revision={record.plan_revision} key={JSON.stringify([record.plan_revision,record.node.id,record.attempt_id??record.job_id])}><Disclosure><DisclosureLabel>{record.node.id} · {graphGraphLabel(record.state,language)} · {t.plan} {record.plan_revision}</DisclosureLabel><p>{record.node.goal}</p>{record.node.dependencies.length>0&&<p>← {record.node.dependencies.join(' · ')}</p>}{record.blocked_reason&&<p>{record.blocked_reason}</p>}<dl className="goal-graph-facts"><dt>{t.attempt}</dt><dd>{record.attempt_id??'—'}</dd><dt>{t.session}</dt><dd>{record.session_id??'—'}</dd><dt>{t.stop}</dt><dd>{record.execution_kind==='owner'?t.noWorker:record.stop_confirmed?t.yes:t.no}</dd><dt>{t.actual}</dt><dd>{count(record.actual_runtime_ms)} ms</dd><dt>{t.output}</dt><dd>{count(record.actual_output_bytes)}</dd></dl><Disclosure><DisclosureLabel>{t.reserved}</DisclosureLabel><dl className="goal-graph-facts">{Object.entries(record.node.reservation).map(([key,value])=><div key={key}><dt>{key}</dt><dd>{value===null?t.notMeasured:value}</dd></div>)}</dl><p>{t.chargedHint}</p></Disclosure><p>{t.outputHint}</p><p>{t.cancelHint}</p></Disclosure></li>)}</ol>
    <Disclosure><DisclosureLabel>{t.candidate} · {view.candidates.length}</DisclosureLabel>{view.candidates.map(candidate=><article key={candidate.id}><Title order={4}>{candidate.node_id} · {candidate.id}</Title><p>{t.plan} {candidate.plan_revision} · {t.attempt} {candidate.attempt_id}</p>{candidate.artifacts.map(artifact=><GoalGraphArtifact key={artifact.artifact_id} value={artifact} language={language}/>)}<Disclosure><DisclosureLabel>{t.details}</DisclosureLabel><pre>{JSON.stringify(candidate,null,2)}</pre></Disclosure></article>)}</Disclosure>
    <Disclosure><DisclosureLabel>{t.validations} · {view.validations.length}</DisclosureLabel>{view.validations.map(check=><article key={check.id}><Title order={4}>{check.node_id} · {graphGraphLabel(check.state,language)}</Title><p>{check.scope} · {check.correctness}</p><dl className="goal-graph-facts"><dt>{t.definition}</dt><dd>{check.rule_id} · <Code>{check.definition_digest}</Code></dd><dt>{t.stop}</dt><dd>{check.stop_confirmed?t.yes:t.no}</dd></dl><p>{t.noAccept}</p><Disclosure><DisclosureLabel>{t.details}</DisclosureLabel><pre>{JSON.stringify(check.observation_json===undefined?check:(({observation:_originalValue,...envelope})=>envelope)(check),null,2)}</pre>{check.observation_json!==undefined&&<><p>{language==='zh'?'observation：完整原始 JSON':'observation: complete original JSON'}</p><pre data-testid="goal-graph-original-observation">{check.observation_json}</pre></>}</Disclosure></article>)}</Disclosure>
    <Disclosure><DisclosureLabel>{t.decisions} · {view.owner_decisions.length}</DisclosureLabel>{view.owner_decisions.map(decision=><article key={decision.id}><Title order={4}>{decision.node_id} · {graphGraphLabel(decision.decision,language)}</Title><dl className="goal-graph-facts"><dt>{t.plan}</dt><dd>{decision.plan_revision}</dd><dt>{t.criterion}</dt><dd><Code>{decision.criterion_digest}</Code></dd></dl>{decision.candidate_refs.map(ref=><GoalGraphArtifact key={ref.candidate_id+':'+ref.artifact_id} value={ref} language={language}/>)}<Disclosure><DisclosureLabel>{t.details}</DisclosureLabel><pre>{JSON.stringify(decision,null,2)}</pre></Disclosure></article>)}</Disclosure>
    </Disclosure>
  </section>;
}
