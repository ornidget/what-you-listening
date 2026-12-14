export function formatTime(ms) {
  if (ms == null || !Number.isFinite(ms)) return '–:––';
  const total = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = String(total % 60).padStart(2, '0');
  return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${s}` : `${m}:${s}`;
}

/** Posição atual: a última confirmada pela fonte + tempo decorrido se tocando. */
export function livePosition(track, status, now) {
  if (!track || track.positionMs == null) return null;
  let pos = track.positionMs;
  if (status === 'playing' && track.positionUpdatedAt) {
    pos += Math.max(0, now - Date.parse(track.positionUpdatedAt));
  }
  return track.durationMs ? Math.min(pos, track.durationMs) : pos;
}

export async function copyText(text) {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    // WebKitGTK pode não expor a Clipboard API; fallback clássico.
    const area = document.createElement('textarea');
    area.value = text;
    area.style.position = 'fixed';
    area.style.opacity = '0';
    document.body.appendChild(area);
    area.select();
    const ok = document.execCommand('copy');
    area.remove();
    return ok;
  }
}

/** "12 s", "8 min", "1 h 5 min" traduzidos (recebe a função `t` do i18next). */
export function sinceText(t, connectedAt, now) {
  const secs = Math.max(0, Math.floor((now - Date.parse(connectedAt)) / 1000));
  if (secs < 60) return t('common.seconds', { n: secs });
  if (secs < 3600) return t('common.minutes', { n: Math.floor(secs / 60) });
  return t('common.hoursMinutes', { h: Math.floor(secs / 3600), m: Math.floor((secs % 3600) / 60) });
}
