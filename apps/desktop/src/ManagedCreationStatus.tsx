import {useCallback, useEffect, useRef, useState, useSyncExternalStore} from 'react';
import {clientRecoveryRequiredEvent, DaemonError} from './api';
import type {Language} from './i18n';
import {
  publishRecoveryTerminal, recoveryBinding, recoveryCenterApi, recoveryMarkerKey,
  type RecoveryMarker, type RecoveryOutcome,
} from './recovery-center-api';
import {recoveryCenterMessages} from './recovery-center-i18n';

interface Operation {
  markerKey: string;
  inFlight: boolean;
  uncertain: boolean;
}

// A Native cancellation can outlive a visit to the capability page.
const operations = new Map<string, Operation>();
const listeners = new Set<() => void>();
let version = 0;
function publish() {
  version++;
  for (const listener of listeners) listener();
}
function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}

function useManagedCreationStatus(kind: RecoveryMarker['kind'], onSettled?: () => void) {
  useSyncExternalStore(subscribe, () => version);
  const [entries, setEntries] = useState<RecoveryMarker[]>([]);
  const [outcomes, setOutcomes] = useState<RecoveryOutcome[]>([]);
  const [error, setError] = useState(false);
  const [entryErrors, setEntryErrors] = useState(new Set<string>());
  const [loading, setLoading] = useState(false);
  const mounted = useRef(false);
  const epoch = useRef(0);
  const current = useRef(entries);
  const known = useRef(new Map<string, string>());

  const refresh = useCallback(async () => {
    const stamp = ++epoch.current;
    setLoading(true);
    try {
      const list = await recoveryCenterApi.list(kind);
      if (!mounted.current || stamp !== epoch.current) return;
      for (const marker of list) {
        const key = recoveryMarkerKey(marker);
        const prior = known.current.get(marker.entry_id);
        if (prior && prior !== key) throw new Error('Request identity changed');
      }
      for (const marker of list) known.current.set(marker.entry_id, recoveryMarkerKey(marker));
      current.current = list;
      setEntries(list);
      setError(false);
    } catch {
      if (mounted.current && stamp === epoch.current) setError(true);
    } finally {
      if (mounted.current && stamp === epoch.current) setLoading(false);
    }
  }, [kind]);

  useEffect(() => {
    mounted.current = true;
    void refresh();
    const required = () => { void refresh(); };
    window.addEventListener(clientRecoveryRequiredEvent, required);
    return () => {
      mounted.current = false;
      epoch.current++;
      window.removeEventListener(clientRecoveryRequiredEvent, required);
    };
  }, [refresh]);

  async function operate(marker: RecoveryMarker, abandon: boolean) {
    const markerKey = recoveryMarkerKey(marker);
    const prior = operations.get(marker.entry_id);
    const isCurrent = () => current.current.some(entry => recoveryMarkerKey(entry) === markerKey);
    if (!mounted.current || !isCurrent() || [...operations.values()].some(operation => operation.inFlight)
        || (prior && prior.markerKey !== markerKey) || (abandon && prior?.uncertain)) return;

    const captured = {markerKey, inFlight: true, uncertain: prior?.uncertain ?? false};
    operations.set(marker.entry_id, captured);
    publish();
    const stamp = ++epoch.current;
    setLoading(false);
    setEntryErrors(previous => {
      const next = new Set(previous);
      next.delete(marker.entry_id);
      return next;
    });
    try {
      const outcome = await (abandon ? recoveryCenterApi.abandon(marker) : recoveryCenterApi.get(marker));
      if (operations.get(marker.entry_id) !== captured) return;
      if (outcome.state !== 'unresolved') {
        publishRecoveryTerminal({binding: recoveryBinding(outcome.marker), state: outcome.state, connection: outcome.connection});
        captured.uncertain = false;
      }
      if (!mounted.current || stamp !== epoch.current || !isCurrent()) return;
      captured.uncertain = outcome.state === 'unresolved' && abandon;
      setOutcomes(previous => [...previous.filter(result => result.marker.entry_id !== marker.entry_id), outcome]);
      if (outcome.state !== 'unresolved') {
        current.current = current.current.filter(entry => entry.entry_id !== marker.entry_id);
        setEntries(current.current);
        onSettled?.();
        void refresh();
      }
    } catch (error) {
      if (operations.get(marker.entry_id) === captured && abandon) {
        const knownUnexecuted = error instanceof DaemonError && error.code !== 'OUTCOME_UNKNOWN'
          && ['none', 'not_started'].includes(error.sideEffectState);
        if (!knownUnexecuted) captured.uncertain = true;
      }
      if (mounted.current && stamp === epoch.current) setEntryErrors(previous => new Set([...previous, marker.entry_id]));
    } finally {
      if (operations.get(marker.entry_id) === captured) {
        captured.inFlight = false;
        if (!captured.uncertain) operations.delete(marker.entry_id);
        publish();
      }
    }
  }

  return {entries, outcomes, error, entryErrors, loading, refresh, operate};
}

interface Props {
  language: Language;
  kind: RecoveryMarker['kind'];
  onPendingChange?: (pending: boolean) => void;
  onSettled?: () => void;
}

export function ManagedCreationStatus({language, kind, onPendingChange, onSettled}: Props) {
  const {entries, outcomes, error, entryErrors, loading, refresh, operate} = useManagedCreationStatus(kind, onSettled);
  const pending = entries.length > 0;
  useEffect(() => { onPendingChange?.(pending); }, [onPendingChange, pending]);
  useEffect(() => () => { onPendingChange?.(false); }, [onPendingChange]);
  if (!entries.length && !outcomes.length && !error) return null;
  const t = recoveryCenterMessages[language];
  const busy = loading || [...operations.values()].some(operation => operation.inFlight);

  return <section aria-label={t.title}>
    <h3>{t.title}</h3>
    <button type="button" disabled={busy} onClick={() => void refresh()}>{t.refresh}</button>
    {loading && <p role="status">{t.loading}</p>}
    {error && <p role="alert">{t.unknown}</p>}
    {entries.map(marker => {
      const operation = operations.get(marker.entry_id);
      const result = outcomes.find(item => item.marker.entry_id === marker.entry_id);
      return <article key={marker.entry_id}>
        <h4>{kind === 'managed_skill' ? t.skill : t.mcp} · {t[marker.operation]}</h4>
        <p>{t.base}: {marker.base_connection_id} · {marker.base_connection_revision}</p>
        <details>
          <summary>{t.identity}</summary>
          <dl>
            <dt>Entry ID</dt><dd>{marker.entry_id}</dd>
            <dt>Request key</dt><dd>{marker.request_key}</dd>
            <dt>Preview digest</dt><dd>{marker.preview_digest}</dd>
            <dt>{t.created}</dt><dd>{marker.created_at}</dd>
          </dl>
        </details>
        <button type="button" disabled={busy} onClick={() => void operate(marker, false)}>{t.check}</button>
        <p>{t.cancelHelp}</p>
        <button type="button" disabled={busy || operation?.uncertain} onClick={() => void operate(marker, true)}>{t.cancel}</button>
        {operation?.inFlight && <p role="status">{t.pending}</p>}
        {operation?.uncertain && <p>{t.uncertain}</p>}
        {entryErrors.has(marker.entry_id) && <p role="alert">{t.error}</p>}
        {result?.state === 'unresolved' && <p>{t.unresolved}</p>}
      </article>;
    })}
    {outcomes.filter(result => result.state !== 'unresolved').map(result => <article key={result.marker.entry_id}>
      <h4>{result.state === 'confirmed' ? t.confirmed : t.abandoned}</h4>
      <details><summary>{t.identity}</summary><p>{result.marker.entry_id}</p></details>
      {result.connection && <>
        <p>{result.connection.name} · {result.connection.id}</p>
        <p>{t.probe}: {result.connection.probe_state}</p>
        <p>{t.destination}</p>
      </>}
    </article>)}
  </section>;
}
