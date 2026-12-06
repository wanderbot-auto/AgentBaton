import React, { useSyncExternalStore } from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './App';
import './style.css';
import './workspace-preview.css';

const workspaceHash = '#workspace-preview';
function isWorkspacePreview() {
  return window.location.hash === workspaceHash;
}
function subscribeWorkspace(listener: () => void) {
  window.addEventListener('hashchange', listener);
  return () => window.removeEventListener('hashchange', listener);
}
function Desktop() {
  const preview = useSyncExternalStore(subscribeWorkspace, isWorkspacePreview);
  function switchWorkspace() {
    window.location.hash = preview ? '' : workspaceHash;
    if (preview) {
      window.history.replaceState(window.history.state, '', window.location.pathname + window.location.search);
    }
  }
  return <App workspacePreview={preview} onSwitchWorkspace={switchWorkspace} />;
}

createRoot(document.getElementById('root')!).render(<React.StrictMode><Desktop /></React.StrictMode>);
