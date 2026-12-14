import { useEffect, useState } from 'react';
import { getCompatReport, getMediaState, getServerStatus, onBackendEvent } from '../services/tauri.js';

// Estado inicial por comando + atualizações por evento: nada de polling.
function useBackendValue(load, eventName) {
  const [value, setValue] = useState(null);
  useEffect(() => {
    let alive = true;
    const stop = onBackendEvent(eventName, (payload) => alive && setValue(payload));
    load().then((v) => alive && setValue((cur) => cur ?? v)).catch(() => {});
    return () => {
      alive = false;
      stop();
    };
  }, [load, eventName]);
  return value;
}

export const useMediaState = () => useBackendValue(getMediaState, 'media-state');
export const useCompatReport = () => useBackendValue(getCompatReport, 'compat-report');
export const useServerStatus = () => useBackendValue(getServerStatus, 'server-status');

/** Relógio que só "anda" quando `active` (ex.: música tocando). */
export function useTicker(active, intervalMs = 250) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!active) return undefined;
    setNow(Date.now());
    const id = setInterval(() => setNow(Date.now()), intervalMs);
    return () => clearInterval(id);
  }, [active, intervalMs]);
  return now;
}
