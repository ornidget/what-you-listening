//! Textos da bandeja nos seis idiomas da interface.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceLabel {
    Connected,
    Connecting,
    Error,
    NotSupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndpointLabel {
    Running(u16),
    Error(u16),
    Starting,
    Stopped,
}

pub struct Strings {
    pub open: &'static str,
    pub quit: &'static str,
    pub source: &'static str,
    pub endpoint: &'static str,
    connected: &'static str,
    connecting: &'static str,
    error: &'static str,
    not_supported: &'static str,
    running: &'static str,
    starting: &'static str,
    stopped: &'static str,
}

pub fn strings(lang: &str) -> Strings {
    match lang {
        "pt-BR" => Strings {
            open: "Abrir Ornidget", quit: "Sair completamente", source: "Fonte:", endpoint: "Endpoint:",
            connected: "conectada", connecting: "conectando…", error: "erro", not_supported: "sem suporte neste sistema",
            running: "ativo na porta", starting: "iniciando…", stopped: "parado",
        },
        "pt-PT" => Strings {
            open: "Abrir o Ornidget", quit: "Sair completamente", source: "Fonte:", endpoint: "Endpoint:",
            connected: "ligada", connecting: "a ligar…", error: "erro", not_supported: "sem suporte neste sistema",
            running: "ativo na porta", starting: "a iniciar…", stopped: "parado",
        },
        "es-ES" => Strings {
            open: "Abrir Ornidget", quit: "Salir por completo", source: "Fuente:", endpoint: "Endpoint:",
            connected: "conectada", connecting: "conectando…", error: "error", not_supported: "no compatible en este sistema",
            running: "activo en el puerto", starting: "iniciando…", stopped: "detenido",
        },
        "ja" => Strings {
            open: "Ornidget を開く", quit: "完全に終了", source: "ソース:", endpoint: "エンドポイント:",
            connected: "接続済み", connecting: "接続中…", error: "エラー", not_supported: "このシステムでは未対応",
            running: "ポートで稼働中", starting: "起動中…", stopped: "停止中",
        },
        "ko" => Strings {
            open: "Ornidget 열기", quit: "완전히 종료", source: "소스:", endpoint: "엔드포인트:",
            connected: "연결됨", connecting: "연결 중…", error: "오류", not_supported: "이 시스템에서 지원되지 않음",
            running: "포트에서 실행 중", starting: "시작 중…", stopped: "중지됨",
        },
        _ => Strings {
            open: "Open Ornidget", quit: "Quit completely", source: "Source:", endpoint: "Endpoint:",
            connected: "connected", connecting: "connecting…", error: "error", not_supported: "not supported on this system",
            running: "running on port", starting: "starting…", stopped: "stopped",
        },
    }
}

pub fn source_text(l: &Strings, s: SourceLabel) -> String {
    match s {
        SourceLabel::Connected => l.connected,
        SourceLabel::Connecting => l.connecting,
        SourceLabel::Error => l.error,
        SourceLabel::NotSupported => l.not_supported,
    }
    .to_owned()
}

pub fn endpoint_text(l: &Strings, e: EndpointLabel) -> String {
    match e {
        EndpointLabel::Running(p) => format!("{} {p}", l.running),
        EndpointLabel::Error(p) => format!("{} {p}", l.error),
        EndpointLabel::Starting => l.starting.to_owned(),
        EndpointLabel::Stopped => l.stopped.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_all_texts_and_falls_back_to_english() {
        for lang in ["en", "pt-BR", "pt-PT", "es-ES", "ja", "ko", "xx"] {
            let l = strings(lang);
            for text in [l.open, l.quit, l.source, l.endpoint, l.connected, l.connecting, l.error, l.not_supported, l.running, l.starting, l.stopped] {
                assert!(!text.is_empty(), "{lang}");
            }
        }
        assert_eq!(strings("xx").open, "Open Ornidget");
        assert_eq!(endpoint_text(&strings("pt-BR"), EndpointLabel::Running(1997)), "ativo na porta 1997");
    }
}
