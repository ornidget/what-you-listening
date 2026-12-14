// Operações sobre as configurações de seleção de fonte (funções puras).

export const withSelection = (settings, patch) => ({ ...settings, selection: { ...settings.selection, ...patch } });

export const selectManual = (settings, appId) => withSelection(settings, { mode: 'manual', manualApp: appId });

export const selectAuto = (settings) => withSelection(settings, { mode: 'auto' });

export function ignoreApp(settings, app) {
  const { selection } = settings;
  return withSelection(settings, {
    ignored: [...selection.ignored.filter((a) => a.id !== app.id), app],
    priorities: selection.priorities.filter((a) => a.id !== app.id),
    manualApp: selection.manualApp === app.id ? null : selection.manualApp,
  });
}

export const unignoreApp = (settings, id) =>
  withSelection(settings, { ignored: settings.selection.ignored.filter((a) => a.id !== id) });

export const addPriority = (settings, app) =>
  withSelection(settings, { priorities: [...settings.selection.priorities.filter((a) => a.id !== app.id), app] });

export const removePriority = (settings, id) =>
  withSelection(settings, { priorities: settings.selection.priorities.filter((a) => a.id !== id) });

export function movePriority(settings, from, to) {
  const list = [...settings.selection.priorities];
  if (from === to || from < 0 || to < 0 || from >= list.length || to >= list.length) return settings;
  const [item] = list.splice(from, 1);
  list.splice(to, 0, item);
  return withSelection(settings, { priorities: list });
}

/** Apps (únicos por appId) das sessões detectadas. */
export function detectedApps(sessions) {
  const seen = new Map();
  for (const s of sessions ?? []) if (!seen.has(s.appId)) seen.set(s.appId, { id: s.appId, name: s.playerName });
  return [...seen.values()];
}
