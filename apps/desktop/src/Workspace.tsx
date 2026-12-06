import { useLayoutEffect, useRef, type CSSProperties, type ReactNode, type RefObject } from 'react';
import { Icon, type IconName } from './Icons';
import type { Language } from './i18n';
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
        <span className="workspace-theme-preview-bar"><Icon name="task" /></span>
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

export function WorkspaceSpecification({ language }: { language: Language }) {
  const zh = language === 'zh';
  const geometry = [
    [zh ? '工作区、顶栏、底栏与抽屉' : 'Workspace, bars and sheets', '1280 px'],
    [zh ? '任务卡片' : 'Task cards', zh ? '每行 2–6 张' : '2–6 per row'],
    [zh ? '任务详情与快捷对话' : 'Task details and quick conversation', '1120 px'],
    [zh ? '任务对话输入面板' : 'Task message composer', '864 px'],
    [zh ? '标准弹窗 / 执行与授权弹窗' : 'Standard / execution and authorization dialogs', '640 / 800 px'],
    [zh ? '窗口内容边距' : 'Window content insets', '16–40 px'],
    [zh ? '控件 / 卡片 / 抽屉与弹窗圆角' : 'Control / card / sheet and dialog radii', '3 / 4 / 6 px'],
    [zh ? '控件高度' : 'Control height', zh ? '36 px / 窄窗 44 px' : '36 px / 44 px in narrow windows'],
    [zh ? '间距' : 'Spacing', '4 / 8 / 12 / 16 / 24 / 32 / 40 px'],
  ];
  const typography = [
    [zh ? '页面标题' : 'Page heading', '28 / 36 px'],
    [zh ? '抽屉与弹窗标题' : 'Sheet and dialog heading', '20 / 28 px'],
    [zh ? '区块标题' : 'Section heading', '16 / 24 px'],
    [zh ? '任务卡标题' : 'Task title', '14 / 20 px'],
    [zh ? '正文与表单标签' : 'Body and field labels', '14 / 22 px'],
    [zh ? '说明和状态' : 'Metadata and status', '12 / 18 px'],
  ];
  return <div className="workspace-specification">
    {[
      { title: zh ? '布局与圆角' : 'Layout and corners', rows: geometry },
      { title: zh ? '文字层级' : 'Typography', rows: typography },
    ].map(({ title, rows }) => <section key={title}>
      <h3>{title}</h3>
      <table><thead><tr><th>{zh ? '位置' : 'Element'}</th><th>{zh ? '尺寸' : 'Size'}</th></tr></thead>
        <tbody>{rows.map(([label, value]) => <tr key={label}><th scope="row">{label}</th><td>{value}</td></tr>)}</tbody>
      </table>
    </section>)}
    <section>
      <h3>{zh ? '控件状态' : 'Control states'}</h3>
      <div className="workspace-control-samples">
        <span className="workspace-control-sample primary">{zh ? '主要操作' : 'Primary'}</span>
        <span className="workspace-control-sample">{zh ? '次要操作' : 'Secondary'}</span>
        <span className="workspace-control-sample selected">{zh ? '已选中' : 'Selected'}</span>
        <button type="button" disabled>{zh ? '不可用' : 'Unavailable'}</button>
        <select aria-label={zh ? '选择框示例' : 'Select example'} defaultValue="">
          <option value="">{zh ? '选择项目' : 'Choose a project'}</option>
          <option value="local">{zh ? '本机' : 'Local'}</option>
        </select>
      </div>
      <p className="error">{zh ? '无法读取选定文件夹。' : 'Could not read the selected folder.'}</p>
    </section>
  </div>;
}
