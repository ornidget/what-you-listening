// Única porta de entrada do frontend para o backend. Os componentes não
// chamam `invoke`/`listen` diretamente, o que mantém a fronteira clara.
import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

export const runningInTauri = isTauri();

function call(command, args) {
  if (!runningInTauri) {
    return Promise.reject(new Error('Ornidget precisa ser executado pelo Tauri (npm run tauri:dev).'));
  }
  return invoke(command, args);
}

export const getAppInfo = () => call('get_app_info');
export const appReady = () => call('app_ready');
export const getAppSettings = () => call('get_app_settings');
export const saveAppSettings = (settings) => call('save_app_settings', { settings });
export const getMediaState = () => call('get_media_state');
export const getAutostartEnabled = () => call('get_autostart_enabled');
export const getCompatReport = () => call('get_compat_report');
export const runCompatCheck = () => call('run_compat_check');
export const getDiagnostics = () => call('get_diagnostics');
export const setTrayLanguage = (language) => call('set_tray_language', { language });
export const openDocsLink = (url) => call('open_docs_link', { url });
export const getServerStatus = () => call('get_server_status');
export const restartServer = () => call('restart_server');
export const openEndpoint = (target) => call('open_endpoint', { target });
export const openProjectPage = () => call('open_project_page');

/** Assina um evento do backend; devolve a função de cancelamento. */
export function onBackendEvent(name, handler) {
  if (!runningInTauri) return () => {};
  const pending = listen(name, (e) => handler(e.payload));
  return () => {
    pending.then((unlisten) => unlisten());
  };
}
