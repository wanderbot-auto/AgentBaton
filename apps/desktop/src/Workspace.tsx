import { useLayoutEffect, useRef, type CSSProperties, type ReactNode, type RefObject } from 'react';
import { Icon, type IconName } from './Icons';
import { workspaceThemes, type WorkspaceTheme } from './workspace-themes';

export type WorkspacePanel = 'capabilities' | 'history' | 'settings';

const tools: { panel: WorkspacePanel; icon: IconName }[] = [
  { panel: 'capabilities', icon: 'capabilities' },
  { panel: 'history', icon: 'history' },
  { panel: 'settings', icon: 'settings' },
];

export function WorkspaceDock({
  panel, labels, navigationLabel, closeLabel, connection, opener, onToggle, onClose, categories, children,
}: {
  panel: WorkspacePanel | null;
  labels: Record<WorkspacePanel, string>;
  navigationLabel: string;
  closeLabel: string;
  connection: ReactNode;
  opener: RefObject<HTMLElement | null>;
  onToggle: (panel: WorkspacePanel) => void;
  onClose: () => void;
  categories: ReactNode;
  children: ReactNode;
}) {
  const closeButton = useRef<HTMLButtonElement>(null);
  const scrollArea = useRef<HTMLDivElement>(null);
  const dock = useRef<HTMLElement>(null);
  const previousPanel = useRef<WorkspacePanel | null>(null);
  const activeTool = tools.find(tool => tool.panel === panel);

  useLayoutEffect(() => {
    if (panel) {
      closeButton.current?.focus();
      if (scrollArea.current) scrollArea.current.scrollTop = 0;
    } else if (previousPanel.current) {
      const target = opener.current;
      if (target?.isConnected && !target.closest('[inert], [hidden]')) target.focus();
      if (!target || document.activeElement !== target) {
        dock.current?.querySelector<HTMLButtonElement>(`[data-workspace-tool="${previousPanel.current}"]`)?.focus();
      }
      opener.current = null;
    }
    previousPanel.current = panel;
  }, [opener, panel]);

  return <>
    {panel && activeTool && <>
      <div className="workspace-scrim" aria-hidden="true" onClick={onClose} />
      <section className="workspace-sheet" role="dialog" aria-labelledby="workspace-sheet-title" id="workspace-sheet">
        <header className="workspace-sheet-heading">
          <div className="workspace-frame">
            <Icon name={activeTool.icon} />
            <h2 id="workspace-sheet-title">{labels[panel]}</h2>
            <button type="button" className="icon-button" ref={closeButton} aria-label={closeLabel} title={`${closeLabel} (Esc)`} onClick={onClose}>
              <Icon name="close" />
            </button>
          </div>
        </header>
        <div className="workspace-sheet-body workspace-frame">
          <aside className="workspace-rail">{categories}</aside>
          <div className="workspace-sheet-scroll" role="region" aria-labelledby="workspace-sheet-title" tabIndex={0} ref={scrollArea}>{children}</div>
        </div>
      </section>
    </>}
    <footer className="workspace-dock">
      <div className="workspace-frame">
      <nav ref={dock} aria-label={navigationLabel}>
        {tools.map(({ panel: tool, icon }) => <button
          key={tool}
          type="button"
          data-workspace-tool={tool}
          aria-expanded={panel === tool}
          aria-controls={panel === tool ? 'workspace-sheet' : undefined}
          onClick={() => onToggle(tool)}
        >
          <Icon name={icon} />
          {labels[tool]}
        </button>)}
      </nav>
      {connection}
      </div>
    </footer>
  </>;
}

export function WorkspaceMeter({ value, position }: { value: number | null; position: number }) {
  return <span className="workspace-meter" aria-hidden="true"><span
    className="workspace-ring"
    style={{ '--task-value': `${value ?? 0}%`, '--ring-delay': `${position % 6 * 28}ms` } as CSSProperties}
    data-unknown={value === null || undefined}
  >{value === null ? '—' : `${value}%`}</span></span>;
}

export function WorkspaceAppearance({ theme, onChange, previewTitle, previewState }: {
  theme: WorkspaceTheme;
  onChange: (theme: WorkspaceTheme) => void;
  previewTitle: string;
  previewState: string;
}) {
  return <div className="workspace-theme-options" role="radiogroup" aria-labelledby="workspace-appearance-label">
    {workspaceThemes.map(({ id, name }) => <label className="workspace-theme-option" key={id}>
      <span className="workspace-theme-preview" data-workspace-theme={id} aria-hidden="true">
        <span className="workspace-theme-preview-task">
          <WorkspaceMeter value={60} position={0} />
          <span className="workspace-theme-preview-info">
            <strong>{previewTitle}</strong>
            <span className="task-state state-running"><span className="status-dot" />{previewState}</span>
          </span>
        </span>
      </span>
      <span className="workspace-theme-choice">
        <input type="radio" name="workspace-theme" value={id} checked={theme === id}
          onChange={() => onChange(id)} />
        <span>{name}</span>
      </span>
    </label>)}
  </div>;
}
