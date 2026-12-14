//! Windows: processos (ToolHelp) e atividade de áudio (Core Audio, sessões do
//! dispositivo de saída padrão). Só leitura; nada é injetado nem lido da memória
//! de outros processos.

use std::collections::HashSet;
use std::path::PathBuf;

use windows::core::{Interface, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::{
    eConsole, eRender, AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
    MMDeviceEnumerator,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};

use super::{Discovery, Proc};

pub fn discover() -> Discovery {
    let active = audio_active_pids().unwrap_or_default();
    Discovery {
        processes: processes(&active),
        // Aplicativos instalados (registro/AppPaths) e versão do arquivo ainda não são lidos.
        installed: Vec::new(),
        limits: vec!["no_installed_apps_discovery", "no_version_detection", "audio_default_device_only"],
    }
}

fn processes(active: &HashSet<u32>) -> Vec<Proc> {
    let mut list: Vec<Proc> = Vec::new();
    // SAFETY: chamadas ToolHelp com estrutura inicializada com o tamanho correto;
    // o handle do snapshot é sempre fechado.
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return list };
        let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(snapshot, &mut entry).is_ok();
        while ok {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            let file = String::from_utf16_lossy(&entry.szExeFile[..len]);
            let name = file.trim_end_matches(".exe").trim_end_matches(".EXE").to_ascii_lowercase();
            let pid = entry.th32ProcessID;
            if !name.is_empty() && pid != 0 && !list.iter().any(|p| p.name == name) {
                list.push(Proc { exe: exe_path(pid), name, pid, audio_active: active.contains(&pid) });
            } else if let Some(p) = list.iter_mut().find(|p| p.name == name) {
                p.audio_active |= active.contains(&pid);
            }
            ok = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list
}

fn exe_path(pid: u32) -> Option<PathBuf> {
    // SAFETY: handle com acesso mínimo, fechado em seguida; o buffer tem o tamanho informado.
    unsafe {
        let handle: HANDLE = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let result = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(handle);
        result.ok()?;
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
    }
}

/// PIDs com sessão de áudio **ativa** no dispositivo de saída padrão.
fn audio_active_pids() -> windows::core::Result<HashSet<u32>> {
    let mut pids = HashSet::new();
    // SAFETY: COM inicializado e liberado nesta mesma thread; interfaces são liberadas ao sair de escopo.
    unsafe {
        let initialized = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let result = (|| -> windows::core::Result<()> {
            let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
            let sessions = manager.GetSessionEnumerator()?;
            for i in 0..sessions.GetCount()? {
                let control = sessions.GetSession(i)?;
                if control.GetState()? != AudioSessionStateActive {
                    continue;
                }
                let control2: IAudioSessionControl2 = control.cast()?;
                let pid = control2.GetProcessId()?;
                if pid != 0 {
                    pids.insert(pid);
                }
            }
            Ok(())
        })();
        if initialized {
            CoUninitialize();
        }
        result?;
    }
    Ok(pids)
}
