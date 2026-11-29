import { useSyncExternalStore, type Ref } from 'react';
import { Button, Form, Select, SelectOption, Textarea } from './ui';
import { Icon } from './Icons';
import { canvasMessages } from './canvas-i18n';
import { messages, type Language } from './i18n';
import type { Project } from './api';

export class TaskDrafts {
  private readonly values = new Map<string | undefined, string>();
  private readonly listeners = new Set<() => void>();

  read(taskId: string | undefined) {
    return this.values.get(taskId) ?? '';
  }

  write(taskId: string | undefined, text: string) {
    if (this.read(taskId) === text) return;
    if (text) this.values.set(taskId, text);
    else this.values.delete(taskId);
    for (const listener of this.listeners) listener();
  }

  clearIfUnchanged(taskId: string | undefined, submitted: string) {
    if (this.read(taskId) === submitted) this.write(taskId, '');
  }

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => { this.listeners.delete(listener); };
  };
}

interface Props {
  taskId?: string;
  recipient?: string;
  language: Language;
  drafts: TaskDrafts;
  inputRef: Ref<HTMLTextAreaElement>;
  hidden: boolean;
  busy: boolean;
  readOnly: boolean;
  lockedReason?: string;
  projects: Project[];
  projectId: string;
  onProject: (id: string) => void;
  onEditGoal: () => void;
  onSubmit: (text: string) => void;
}

export function TaskComposer({ taskId, recipient, language, drafts, inputRef, hidden, busy, readOnly, lockedReason,
  projects, projectId, onProject, onEditGoal, onSubmit }: Props) {
  const text = useSyncExternalStore(drafts.subscribe, () => drafts.read(taskId));
  const c = canvasMessages[language], t = messages[language];
  const action = taskId ? c.send : t.create;
  return <div className="composer-wrap" hidden={hidden}>
    <Form className="composer" data-testid="goal-composer" onSubmit={event => {
      event.preventDefault();
      if (!busy && !readOnly && text.trim() && (taskId || !projects.some(project => project.id === projectId && project.archived))) onSubmit(text);
    }}>
      <label className="sr-only" htmlFor="goal">{taskId ? c.message : t.goal}</label>
      <Textarea ref={inputRef} data-testid="goal-input" id="goal" readOnly={readOnly} disabled={readOnly && !!lockedReason} value={text}
        maxLength={taskId ? 16384 : 8192} aria-describedby={lockedReason ? 'composer-observation' : undefined}
        onChange={event => { drafts.write(taskId, event.target.value); if (!taskId) onEditGoal(); }}
        onKeyDown={event => {
          if (event.key !== 'Enter' || event.shiftKey || event.nativeEvent.isComposing) return;
          event.preventDefault();
          if (!busy && !readOnly) event.currentTarget.form?.requestSubmit();
        }}
        placeholder={taskId ? c.messagePlaceholder : c.goalPlaceholder} required rows={2} />
      <div className="composer-controls">
        {!taskId && <label className="composer-project"><Icon name="folder" /><span className="sr-only">{t.project}</span>
          <Select disabled={busy} value={projectId} onChange={onProject}>
            <SelectOption value="">{t.localDrafts}</SelectOption>
            {projects.map(project => <SelectOption key={project.id} value={project.id} disabled={project.archived}>{project.name}{project.archived ? ` (${t.archived})` : ''}</SelectOption>)}
          </Select>
        </label>}
        {recipient && <span className="sr-only">{recipient}</span>}
        {lockedReason && <span id="composer-observation" className="composer-recipient">{lockedReason}</span>}
        <Button type="submit" className="send-button primary" aria-label={action} title={`${action} (Enter)`}
          disabled={busy || readOnly || !text.trim() || (!taskId && projects.some(project => project.id === projectId && project.archived))}><Icon name="send" /></Button>
      </div>
    </Form>
  </div>;
}
