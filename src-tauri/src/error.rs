use serde::{Serialize, Serializer};

/// Erros que podem atravessar a fronteira IPC. O frontend recebe apenas uma
/// mensagem legível, nunca detalhes internos do sistema.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("não foi possível acessar o armazenamento de configurações: {0}")]
    Io(#[from] std::io::Error),
    #[error("configurações inválidas: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("o armazenamento de configurações não está disponível nesta sessão")]
    StorageUnavailable,
    #[error("{0}")]
    Invalid(String),
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}
