//! Registro curto dos últimos erros operacionais, exibido em `/api/v1/status`
//! e na interface. Guarda apenas mensagens técnicas, nunca metadados musicais
//! nem segredos.

use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

const CAPACITY: usize = 20;

#[derive(Debug, Clone)]
pub struct Entry {
    pub at: SystemTime,
    pub message: String,
}

fn store() -> &'static Mutex<VecDeque<Entry>> {
    static STORE: OnceLock<Mutex<VecDeque<Entry>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(VecDeque::with_capacity(CAPACITY)))
}

pub fn record(message: impl Into<String>) {
    // Mensagens técnicas podem citar caminhos (ex.: socket do D-Bus em /run/user/UID):
    // limpa na entrada, então tudo que consome (interface, /status, exportação) já é seguro.
    let home = crate::compat::probe::home();
    let message = crate::privacy::scrub_text(&message.into(), home.as_deref().and_then(|h| h.to_str()));
    let mut q = store().lock().unwrap_or_else(|p| p.into_inner());
    if q.len() == CAPACITY {
        q.pop_front();
    }
    q.push_back(Entry { at: SystemTime::now(), message });
}

/// Do mais recente para o mais antigo.
pub fn recent() -> Vec<Entry> {
    store().lock().unwrap_or_else(|p| p.into_inner()).iter().rev().cloned().collect()
}
