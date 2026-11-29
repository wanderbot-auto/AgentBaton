import { Button, Code, Disclosure, DisclosureLabel, Form, Input, Title } from './ui';
import { useEffect, useRef, useState } from 'react';
import { api, DaemonError, type ManagedWorkspace, type Project } from './api';
import { messages, type Language } from './i18n';
import { DataWorkspaces } from './DataWorkspaces';
import { dataWorkspaceMessages } from './data-workspace-i18n';

interface ProjectsProps {
  projects: Project[];
  selectedId: string;
  onSelect: (id: string) => void;
  refresh: () => Promise<void>;
  connected: boolean;
  language: Language;
}

export function Projects({ projects, selectedId, onSelect, refresh, connected, language }: ProjectsProps) {
  const t = messages[language];
  const copy = language === 'zh'
    ? { details: '项目详情', workspaceDetails: '工作区详情' }
    : { details: 'Project details', workspaceDetails: 'Workspace details' };
  const importForm = useRef<HTMLDetailsElement>(null);
  const [name, setName] = useState('');
  const [path, setPath] = useState('');
  const [replacement, setReplacement] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [workspaces, setWorkspaces] = useState<ManagedWorkspace[]>([]);
  const [dataVersion,setDataVersion]=useState(0);
  const [workspaceLoad, setWorkspaceLoad] = useState<'loading' | 'loaded' | 'error'>('loading');
  const keys = useRef(new Map<string, string>());
  const workspaceRequest = useRef(0);
  const selected = projects.find(project => project.id === selectedId);
  const git = selected?.identity.kind.kind === 'git' ? selected.identity.kind : null;

  useEffect(() => {
    const request = ++workspaceRequest.current;
    setWorkspaces([]);
    setWorkspaceLoad('loading');
    if (!selected || !connected) return;
    void api.workspacesList(selected.id).then(result => {
      if (request === workspaceRequest.current) { setWorkspaces(result); setWorkspaceLoad('loaded'); }
    }).catch(e => {
      if (request === workspaceRequest.current) { setWorkspaceLoad('error'); setError(e instanceof Error ? e.message : String(e)); }
    });
    return () => { ++workspaceRequest.current; };
  }, [selected?.id, selected?.revision, connected, dataVersion]);
  useEffect(() => { setReplacement(''); }, [selected?.id]);

  async function mutate<T>(identity: string, operation: (key: string) => Promise<T>, success?: (value: T) => void) {
    if (busy || !connected) return;
    const key = keys.current.get(identity) ?? crypto.randomUUID();
    keys.current.set(identity, key);
    setBusy(true); setError('');
    try {
      const value = await operation(key);
      keys.current.delete(identity);
      success?.(value);
      await refresh();
    } catch (e) {
      setError((e instanceof Error ? e.message : String(e)) + (e instanceof DaemonError && e.sideEffectState === 'unknown' ? ` ${t.sideEffectUnknown}` : ''));
    } finally { setBusy(false); }
  }
  function importProject(event: React.SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    const nextName = name.trim(), nextPath = path.trim();
    if (!nextName || !nextPath) return;
    void mutate(JSON.stringify(['import',nextName,nextPath]), key => api.projectsImport(nextPath, nextName, key), project => {
      setName(''); setPath('');
      if (importForm.current) {
        importForm.current.open = false;
        importForm.current.querySelector('summary')?.focus();
      }
      onSelect(project.id);
    });
  }
  return <section className="projects" aria-labelledby="projects-heading">
    <Title order={2} id="projects-heading">{t.projects}</Title>
    {error && <div className="error" role="alert"><strong>{t.error}</strong><p>{error}</p></div>}
    <Disclosure ref={importForm} className="secondary-section">
        <DisclosureLabel>{t.importProject}</DisclosureLabel>
        <Form className="project-import" onSubmit={importProject}>
          <label htmlFor="project-name">{t.projectName}</label>
          <Input id="project-name" disabled={busy} value={name} onChange={event => setName(event.target.value)} maxLength={200} required />
          <label htmlFor="project-path">{t.projectPath}</label>
          <Input id="project-path" disabled={busy} value={path} onChange={event => setPath(event.target.value)} maxLength={4096} required placeholder="/absolute/path" />
          <p>{t.importHelp}</p>
          <Button disabled={!connected || busy || !name.trim() || !path.trim()}>{busy ? t.working : t.importProject}</Button>
        </Form>
      </Disclosure>
    <div className="workspace"><section>
      {!projects.length && <p>{t.noProjects}</p>}
      <ul className="task-list">{projects.map(project => <li key={project.id}><Button className="record-button" disabled={busy} aria-pressed={selectedId === project.id} onClick={() => onSelect(project.id)}><strong>{project.name}</strong><span>{project.archived ? t.archived : t.active}</span></Button></li>)}</ul>
    </section>{selected && <section className="inspector" key={selected.id} aria-label={selected.name}>
      <Title order={3}>{selected.name}</Title>
      <p>{git ? (git.dirty ? t.dirty : t.clean) : t.directory}{git?.head && <> · <Code>{git.head.slice(0, 8)}</Code></>}</p>
      <section aria-labelledby="workspaces-heading"><Title order={3} id="workspaces-heading">{t.isolatedWorkspace}</Title>
        <Button disabled={busy || !connected || workspaceLoad !== 'loaded' || selected.archived || !git?.head || workspaces.some(workspace => workspace.state !== 'ready')} onClick={() => {
          if (git?.head) void mutate(JSON.stringify(['workspace',selected.id,git.head]), key => api.workspacesCreate(selected, git.head, key), workspace => setWorkspaces(current => [...current, workspace]));
        }} title={t.workspaceHelp}>{t.createWorkspace}</Button>
        {(selected.archived || !git?.head) && <p className="hint">{t.workspaceUnavailable}</p>}
        {workspaceLoad === 'loading' && <p role="status">{t.loadingWorkspaces}</p>}
        {workspaceLoad === 'loaded' && !workspaces.length && <p>{t.noWorkspaces}</p>}
        <ul className="workspace-list">{workspaces.map(workspace => <li key={workspace.id}>
          <div>{workspace.state === 'ready' ? t.workspaceReady : workspace.state === 'creating' ? t.workspaceCreating : t.workspaceUnknown}
            {workspace.base_revision && <> · <Code>{workspace.base_revision.slice(0, 8)}</Code></>}
          </div>
          {!workspace.identity && <p>{t.unknownRoot}</p>}
          <Disclosure><DisclosureLabel>{copy.workspaceDetails}</DisclosureLabel><dl>
            <dt>{t.workspaceId}</dt><dd>{workspace.id}</dd>
            <dt>{t.workspaceRoot}</dt><dd><Code>{workspace.root}</Code></dd>
            <dt>{dataWorkspaceMessages[language].baseRevision}</dt><dd><Code>{workspace.base_revision}</Code></dd>
          </dl><p className="hint">{t.noLeaseEvidence}</p></Disclosure>
        </li>)}</ul>
      </section>
      <DataWorkspaces key={selected.id} project={selected} connected={connected} language={language} onReady={()=>setDataVersion(value=>value+1)}/>
      <Disclosure className="secondary-section"><DisclosureLabel>{copy.details}</DisclosureLabel>
        <dl>
          <dt>{t.root}</dt><dd><Code>{selected.identity.canonical_root}</Code></dd>
          <dt>{t.projectRevision}</dt><dd>{selected.revision}</dd>
          <dt>{t.observedAt}</dt><dd>{selected.updated_at}</dd>
          {git && <><dt>{t.head}</dt><dd><Code>{git.head}</Code></dd></>}
        </dl>
        <p className="hint">{t.identitySnapshot}</p>
        {git && <p className="hint">{t.workspaceHelp}</p>}
        <Disclosure><DisclosureLabel>{t.reassociate}</DisclosureLabel><Form className="reassociate" onSubmit={event => {
          event.preventDefault();
          if (replacement.trim()) void mutate(JSON.stringify(['reassociate', selected.id, replacement.trim()]), key => api.projectsReassociate(selected, replacement.trim(), key), () => setReplacement(''));
        }}>
          <label htmlFor="replacement-path">{t.reassociatePath}</label>
          <Input id="replacement-path" disabled={busy} value={replacement} onChange={event => setReplacement(event.target.value)} maxLength={4096} required />
          <p className="hint">{t.reassociateHelp}</p>
          <Button disabled={busy || !connected || selected.archived || !replacement.trim()}>{t.reassociate}</Button>
        </Form></Disclosure>
        <Disclosure><DisclosureLabel>{t.archiveProject}</DisclosureLabel>
          <p className="hint">{t.archiveHelp}</p>
          <Button disabled={busy || !connected || selected.archived} onClick={() => void mutate(JSON.stringify(['archive', selected.id]), key => api.projectsArchive(selected, key))}>{t.archiveProject}</Button>
        </Disclosure>
      </Disclosure>
    </section>}</div>
  </section>;
}
