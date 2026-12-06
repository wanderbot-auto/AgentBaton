import { useLayoutEffect, useRef, type ReactNode, type RefObject } from 'react';
import { Icon, type IconName } from './Icons';

export type WorkspacePanel = 'capabilities' | 'history' | 'settings';

const tools: { panel: WorkspacePanel; icon: IconName }[] = [
  { panel: 'capabilities', icon: 'capabilities' },
  { panel: 'history', icon: 'history' },
  { panel: 'settings', icon: 'settings' },
];

export function WorkspaceDock({
  panel, labels, navigationLabel, closeLabel, connection, opener, onToggle, onClose, children,
}: {
  panel: WorkspacePanel | null;
  labels: Record<WorkspacePanel, string>;
  navigationLabel: string;
  closeLabel: string;
  connection: ReactNode;
  opener: RefObject<HTMLElement | null>;
  onToggle: (panel: WorkspacePanel) => void;
  onClose: () => void;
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
          <Icon name={activeTool.icon} />
          <h2 id="workspace-sheet-title">{labels[panel]}</h2>
          <button type="button" className="icon-button" ref={closeButton} aria-label={closeLabel} onClick={onClose}>
            <Icon name="close" />
          </button>
        </header>
        <div className="workspace-sheet-scroll" ref={scrollArea}>{children}</div>
      </section>
    </>}
    <footer className="workspace-dock">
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
    </footer>
  </>;
}
