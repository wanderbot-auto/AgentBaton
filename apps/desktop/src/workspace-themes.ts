export const workspaceThemes = [
  { id: 'one-half-dark', name: 'One Half Dark' },
  { id: '0x96f', name: '0x96f' },
  { id: 'gruvbox-dark', name: 'Gruvbox Dark' },
  { id: 'catppuccin-latte', name: 'Catppuccin Latte' },
] as const;

export type WorkspaceTheme = (typeof workspaceThemes)[number]['id'];

const themeStorageKey = 'agentbaton.theme';

export function initialWorkspaceTheme(): WorkspaceTheme {
  try {
    const stored = localStorage.getItem(themeStorageKey);
    return workspaceThemes.find(({ id }) => id === stored)?.id ?? 'one-half-dark';
  } catch {
    return 'one-half-dark';
  }
}

export function storeWorkspaceTheme(theme: WorkspaceTheme) {
  try {
    localStorage.setItem(themeStorageKey, theme);
  } catch {
    // The theme remains active for this window if storage is unavailable.
  }
}
