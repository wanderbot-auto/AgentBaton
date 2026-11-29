import { Button, Code, Disclosure, DisclosureLabel, Form, Input, Select, SelectOption, Textarea, Title } from './ui';
import { useCallback, useEffect, useRef, useState } from 'react';
import { DaemonError } from './api';
import { sessionApi, type LocalAgentCandidate, type NamedConnection, type ProviderChoice } from './session-api';
import { sessionMessages } from './session-i18n';
import { managementMessages } from './management-i18n';
import {ConnectionDiagnostics} from './ConnectionDiagnostics';
import {connectionDiagnosticMessages} from './connection-diagnostics-i18n';
import {connectionMeetsFloor} from './connection-diagnostics-api';
import type { Language } from './i18n';

const localAgentLabels: Record<LocalAgentCandidate['provider'], string> = {
  codex: 'Codex',
  claude_code: 'Claude Code',
  qoder: 'Qoder CLI',
};

const discoveryMessages = {
  zh: {
    title: '本机 Agent', refresh: '重新扫描', loading: '正在查找本机 Agent…',
    empty: '未发现可用程序。可以在下方手动添加。', manual: '手动添加', failed: '扫描失败。可以重试或手动添加。',
    adapter: '已找到 Claude Code CLI。接入需要 Claude Agent ACP 适配器。',
    add: '添加并探测', path: '程序路径', registered: '已登记', version: '上次探测版本',
  },
  en: {
    title: 'Local agents', refresh: 'Scan again', loading: 'Looking for local agents…',
    empty: 'No installations found. Use the form below to add one.', manual: 'Add manually',
    failed: 'Scan failed. Try again or add an agent manually.',
    adapter: 'Claude Code CLI found. Install the Claude Agent ACP adapter to use it here.',
    add: 'Add and probe', path: 'Program path', registered: 'Registered', version: 'Last probed version',
  },
} as const;

export function Connections({ language, connected, compact = false, registrationOnly = false, onChanged }: { language: Language; connected: boolean; compact?: boolean; registrationOnly?: boolean; onChanged?: () => void }) {
  const t = sessionMessages[language];
  const copy = language === 'zh'
    ? { add: '添加连接', advanced: '启动参数与配置来源' }
    : { add: 'Add connection', advanced: 'Arguments and configuration source' };
  const m = managementMessages[language], discoveryCopy = discoveryMessages[language];
  const [registered, setRegistered] = useState<NamedConnection | null>(null);
  const [records, setRecords] = useState<NamedConnection[]>([]);
  const [discovery, setDiscovery] = useState<{ status: 'loading' | 'ready' | 'failed'; candidates: LocalAgentCandidate[] }>({
    status: 'loading', candidates: [],
  });
  const discoverySequence = useRef(0);
  const [name, setName] = useState('');
  const [executable, setExecutable] = useState('');
  const [argumentsText, setArgumentsText] = useState('');
  const [provider, setProvider] = useState<ProviderChoice>('custom_acp');
  const [configurationMode, setConfigurationMode] = useState<'default' | 'claude_restrictions' | 'codex_policy'>('default');
  const [configurationFile, setConfigurationFile] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const keys = useRef(new Map<string, string>());
  const unresolvedRegistrations = useRef(new Set<string>());
  const readSequence=useRef(0),alive=useRef(false),connectionFlag=useRef(connected),floors=useRef(new Map<string,NamedConnection>());
  if(connectionFlag.current!==connected){connectionFlag.current=connected;++readSequence.current;}
  useEffect(()=>{alive.current=true;return()=>{alive.current=false;++readSequence.current;};},[]);
  const refresh = useCallback(async () => {
    if (!connected) return;
    const stamp=++readSequence.current;
    try { const next=await sessionApi.connectionsList();if(!alive.current||!connectionFlag.current||stamp!==readSequence.current)return;
      if(!Array.isArray(next)||new Set(next.map(c=>c.id)).size!==next.length||next.some(c=>!Number.isSafeInteger(c.revision)||c.revision<1||floors.current.has(c.id)&&!connectionMeetsFloor(c,floors.current.get(c.id)!)))throw new Error('Connection records could not be verified');
      for(const c of next)floors.current.set(c.id,c);setRecords(next);
    }
    catch (e) { if(alive.current&&connectionFlag.current&&stamp===readSequence.current)setError(e instanceof Error ? e.message : String(e)); }
  }, [connected]);
  useEffect(() => { void refresh(); }, [refresh]);
  const scan = useCallback(async () => {
    if (!connected) return;
    const sequence = ++discoverySequence.current;
    const current = () => alive.current && connectionFlag.current && sequence === discoverySequence.current;
    setDiscovery({ status: 'loading', candidates: [] });
    try {
      const candidates = await sessionApi.connectionsDiscover();
      if (!Array.isArray(candidates) || candidates.length > 12 || candidates.some(candidate =>
        !candidate || !Object.hasOwn(localAgentLabels, candidate.provider)
        || typeof candidate.executable !== 'string' || !candidate.executable.startsWith('/')
        || (candidate.status !== 'detected' && !(candidate.provider === 'claude_code' && candidate.status === 'adapter_required'))
      )) throw new Error('Invalid local agent list');
      if (current()) setDiscovery({ status: 'ready', candidates });
    } catch {
      if (current()) setDiscovery({ status: 'failed', candidates: [] });
    }
  }, [connected]);
  useEffect(() => {
    void scan();
    return () => { ++discoverySequence.current; };
  }, [scan]);
  const latestRegistration = registered ? records.find(record => record.id === registered.id) ?? registered : null;
  const hasPendingProbe = latestRegistration?.probe_state === 'pending' || records.some(record => record.probe_state === 'pending');
  useEffect(() => {
    if (!connected || !hasPendingProbe) return;
    let disposed = false;
    let timer: ReturnType<typeof setTimeout>;
    const deadline = Date.now() + 30_000;
    async function tick() {
      await refresh();
      if (disposed) return;
      if (Date.now() < deadline) timer = setTimeout(() => void tick(), 1000);
      else setError(t.probeWait);
    }
    timer = setTimeout(() => void tick(), 1000);
    return () => { disposed = true; clearTimeout(timer); };
  }, [connected, hasPendingProbe, refresh, t.probeWait]);
  async function registerSelection(name: string, executable: string, provider: ProviderChoice, args: string[], source?: string) {
    if (!connected || busy || !name || !executable || source === '') return;
    const fingerprint = JSON.stringify([name, executable, provider, args, source]);
    const key = keys.current.get(fingerprint) ?? crypto.randomUUID();
    keys.current.set(fingerprint, key);
    setBusy(true); setError(''); setRegistered(null);
    try {
      const receipt = source === undefined
        ? await sessionApi.connectionsRegister(name, executable, args, key, provider)
        : await sessionApi.connectionsRegister(name, executable, args, key, provider, source);
      setRegistered(receipt);
      keys.current.delete(fingerprint);
      unresolvedRegistrations.current.delete(fingerprint);
      setName(''); setExecutable(''); setArgumentsText(''); setConfigurationFile(''); setConfigurationMode('default');
      onChanged?.();
      await refresh();
    } catch (e) {
      // A known pre-commit rejection can be reviewed as a fresh proposal on the
      // next user action. Unknown/confirmed outcomes retain their exact key.
      if (!(e instanceof DaemonError) || ['unknown', 'confirmed'].includes(e.sideEffectState)) {
        unresolvedRegistrations.current.add(fingerprint);
      }
      if (!unresolvedRegistrations.current.has(fingerprint) && e instanceof DaemonError && e.sideEffectState === 'not_started'
          && ['INPUT_CHANGED', 'PERMISSION_DENIED', 'STALE_REVISION'].includes(e.code)) keys.current.delete(fingerprint);
      setError((e instanceof Error ? e.message : String(e)) + ((e instanceof DaemonError && e.sideEffectState === 'unknown') || unresolvedRegistrations.current.has(fingerprint) ? ` ${t.uncertain}` : ''));
    } finally { setBusy(false); }
  }
  function register(event: React.SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    const args = provider === 'custom_acp' ? argumentsText.split('\n').map(value => value.trim()).filter(Boolean) : [];
    const source = ((provider === 'claude_code' && configurationMode === 'claude_restrictions') || (provider === 'codex' && configurationMode === 'codex_policy')) ? configurationFile.trim() : undefined;
    void registerSelection(name.trim(), executable.trim(), provider, args, source);
  }

  function recordFor(candidate: LocalAgentCandidate) {
    return records.find(record => record.provider === candidate.provider && record.executable === candidate.executable)
      ?? (latestRegistration?.provider === candidate.provider && latestRegistration.executable === candidate.executable
        ? latestRegistration : undefined);
  }

  const discoveredRegistration = latestRegistration && discovery.candidates.some(candidate =>
    candidate.provider === latestRegistration.provider && candidate.executable === latestRegistration.executable);
  const localAgents = connected && <section aria-label={discoveryCopy.title}>
    <div className="section-heading"><Title order={3}>{discoveryCopy.title}</Title>
      <Button type="button" disabled={busy || discovery.status === 'loading'} onClick={() => void scan()}>{discoveryCopy.refresh}</Button>
    </div>
    {discovery.status !== 'ready' && <p role="status">{discoveryCopy[discovery.status]}</p>}
    {discovery.status === 'ready' && !discovery.candidates.length && <p role="status">{discoveryCopy.empty}</p>}
    {!!discovery.candidates.length && <ul className="connection-list">
      {discovery.candidates.map(candidate => {
        const label = localAgentLabels[candidate.provider];
        const record = recordFor(candidate);
        return <li key={JSON.stringify([candidate.provider, candidate.executable])}>
          <div className="section-heading"><strong>{label}</strong>
            {candidate.status === 'detected' && !record && <Button type="button" disabled={busy}
              aria-label={`${discoveryCopy.add} ${label} · ${candidate.executable}`} onClick={() => {
              void registerSelection(label, candidate.executable, candidate.provider, []);
            }}>{discoveryCopy.add}</Button>}
          </div>
          <Disclosure>
            <DisclosureLabel>{discoveryCopy.path}</DisclosureLabel>
            <Code>{candidate.executable}</Code>
          </Disclosure>
          {candidate.status === 'adapter_required' && <p>{discoveryCopy.adapter}</p>}
          {record && <p role="status">{discoveryCopy.registered} · {{
            ready: m.versionChecked, pending: m.versionPending, failed: m.versionFailed,
          }[record.probe_state] ?? t.unknown}{record.probe_state === 'ready' && record.version_evidence?.version_line &&
            <> · {discoveryCopy.version} <Code>{record.version_evidence.version_line}</Code></>}</p>}
        </li>;
      })}
    </ul>}
  </section>;

  const manualRegistration = <Form className="connection-form" onSubmit={register}>
      <label htmlFor="connection-name">{t.label}</label><Input id="connection-name" value={name} onChange={event => setName(event.target.value)} maxLength={128} disabled={busy} required />
      <label htmlFor="connection-executable">{t.executable}</label><Input id="connection-executable" value={executable} onChange={event => setExecutable(event.target.value)} maxLength={4096} disabled={busy} required />
      <label htmlFor="connection-route">{t.route}</label><Select id="connection-route" value={provider} onChange={selectedValue => { setProvider(selectedValue as ProviderChoice); setConfigurationMode('default'); setConfigurationFile(''); }} disabled={busy}><SelectOption value="custom_acp">Custom ACP</SelectOption><SelectOption value="codex">Codex App Server</SelectOption><SelectOption value="qoder">Qoder ACP</SelectOption><SelectOption value="claude_code">Claude Agent ACP adapter</SelectOption></Select>
      <Disclosure open={(!compact && !registrationOnly) || undefined}><DisclosureLabel>{copy.advanced}</DisclosureLabel>
      <label htmlFor="connection-arguments">{t.arguments}</label><Textarea id="connection-arguments" value={provider === 'custom_acp' ? argumentsText : ''} onChange={event => setArgumentsText(event.target.value)} disabled={busy || provider !== 'custom_acp'} maxLength={8192} rows={3} aria-describedby="arguments-help" /><p id="arguments-help" className="hint">{provider === 'custom_acp' ? t.argumentsHelp : t.generatedArguments}</p>
      <label htmlFor="connection-config-source">{t.configSource}</label><Select id="connection-config-source" value={configurationMode} disabled={busy} onChange={selectedValue => setConfigurationMode(selectedValue as 'default' | 'claude_restrictions' | 'codex_policy')}><SelectOption value="default">{t.configDefault}</SelectOption>{provider === 'claude_code' && <SelectOption value="claude_restrictions">{t.configSelected}</SelectOption>}{provider === 'codex' && <SelectOption value="codex_policy">{t.codexConfigSelected}</SelectOption>}</Select>
      {configurationMode !== 'default' && <><label htmlFor="connection-config-file">{provider === 'codex' ? t.codexConfigFile : t.configFile}</label><Input id="connection-config-file" value={configurationFile} onChange={event => setConfigurationFile(event.target.value)} maxLength={4096} required disabled={busy} aria-describedby="connection-config-help" /><p id="connection-config-help" className="hint">{provider === 'codex' ? t.codexConfigImportHelp : t.configImportHelp}</p></>}
      <p className="hint">{t.noCredentials}</p>
      </Disclosure>
      <p>{t.registerHelp}</p><p>{t.nativeConfirmation}</p><Button className="primary" disabled={!connected || busy || !name.trim() || !executable.trim() || (configurationMode !== 'default' && !configurationFile.trim())}>{busy ? t.working : t.register}</Button>
    </Form>;
  const manualFallback = discovery.status !== 'loading' && !discovery.candidates.some(candidate => candidate.status === 'detected');
  const registration = <>{localAgents}{registrationOnly && connected
    ? <Disclosure open={manualFallback || undefined}>
      <DisclosureLabel>{discoveryCopy.manual}</DisclosureLabel>
      {manualRegistration}
    </Disclosure>
    : manualRegistration}</>;
  return <section aria-label={registrationOnly ? t.connections : undefined} aria-labelledby={registrationOnly ? undefined : "connections-title"}>
    {!registrationOnly && <div className="section-heading"><Title order={2} id="connections-title">{t.connections}</Title><Button type="button" onClick={() => void refresh()} disabled={!connected || busy}>{t.refreshConnections}</Button></div>}
    {error && <div className="error" role="alert"><strong>{t.error}</strong><p>{error}</p></div>}
    {!connected && <p>{t.unavailable}</p>}
    {registrationOnly ? <>
      {latestRegistration && !discoveredRegistration && <p role="status" className="operation-note">{m.registered} · {latestRegistration.name} · {{
        ready: m.versionChecked, pending: m.versionPending, failed: m.versionFailed,
      }[latestRegistration.probe_state] ?? t.unknown}</p>}
      {registration}
    </> : <>
      {!records.length && connected && <p>{t.emptyConnections}</p>}
      <ul className="connection-list">{records.map(connection => <li key={connection.id}>
        <ConnectionEvidence connection={connection} language={language} connected={connected} expanded={!compact} onRefresh={() => void refresh()} />
      </li>)}</ul>
      <Disclosure className="connection-registration secondary-section" open={!compact || undefined}>
        <DisclosureLabel>{compact ? copy.add : t.register}</DisclosureLabel>
        {registration}
      </Disclosure>
    </>}
  </section>;
}

export function ConnectionEvidence({ connection, language, connected, onRefresh, expanded = false, focused = false }: {
  connection: NamedConnection; language: Language; connected: boolean; onRefresh: () => void; expanded?: boolean; focused?: boolean;
}) {
  const t = sessionMessages[language];
  const diagnostic = connectionDiagnosticMessages[language];
  const copy = language === 'zh'
    ? { evidence: '程序与配置证据', exit: '退出码', probeFailed: '未取得版本输出' }
    : { evidence: 'Program and configuration evidence', exit: 'Exit code', probeFailed: 'No version output recorded' };
  const shortTime = new Intl.DateTimeFormat(language, { dateStyle: 'medium', timeStyle: 'short' });
  const probe = connection.version_evidence;
  const observed = probe ? new Date(probe.observed_at_unix_ms) : null;
  const status = connection.probe_state === 'pending' ? t.connecting : t[connection.probe_state] ?? t.unknown;
  return <>
    {!focused && <div className="section-heading"><strong>{connection.name}</strong><span className="task-state">{status}</span></div>}
    <div className="task-facts">
      <span>{diagnostic.historicalProbe}</span>{observed && Number.isFinite(observed.getTime()) && <time dateTime={observed.toISOString()}>{shortTime.format(observed)}</time>}
      {connection.probe_state === 'failed' && <span>{probe?.exit_code != null ? `${copy.exit} ${probe.exit_code}` : copy.probeFailed}</span>}
    </div>
    <ConnectionDiagnostics connection={connection} language={language} connected={connected} onRefresh={onRefresh} />
    <Disclosure className="connection-evidence" open={expanded || undefined}><DisclosureLabel>{copy.evidence}</DisclosureLabel>
      <dl>
        <dt>{t.provider}</dt><dd>{connection.provider}</dd>
        <dt>{t.executable}</dt><dd><Code>{connection.executable}</Code></dd>
        <dt>{t.digest}</dt><dd><Code>{connection.executable_sha256}</Code></dd>
        <dt>{t.version}</dt><dd>{probe?.version_line ?? t.unknown}</dd>
        <dt>{t.probeState}</dt><dd>{probe?.state ?? status}</dd>
        <dt>{t.source}</dt><dd>{probe?.source ?? t.unknown}</dd>
        <dt>{t.host}</dt><dd>{connection.host_id}</dd>
        <dt>{t.environment}</dt><dd>{connection.environment_id}</dd>
        <dt>{t.configOwner}</dt><dd>{connection.config_status}</dd>
        <dt>{t.identity}</dt><dd>{connection.identity_ref} ({connection.identity_status})</dd>
      </dl>
      <p className="hint">{t.probeOnly}</p>
    </Disclosure>
  </>;
}
