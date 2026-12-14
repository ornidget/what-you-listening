//! Texto dos metadados: limpeza, decodificação de bytes e avaliação de qualidade.
//!
//! Princípios (especificação, seção 15.2):
//! - A fronteira de integração entrega **UTF-8**. Os adaptadores atuais já
//!   recebem Unicode do sistema (GSMTC: UTF-16; D-Bus/MPRIS: UTF-8 obrigatório).
//! - Texto UTF-8 válido nunca é reconvertido.
//! - Um encoding legado (Shift-JIS/CP932, EUC-KR, GBK…) só é usado quando a
//!   **origem declara** esse encoding. Bytes inválidos **não** são "adivinhados".
//! - Nada é corrigido: só se remove o que não é texto (NUL e controles).
//! - Problemas suspeitos geram diagnóstico (sem registrar o conteúdo), nunca alteração.

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

use encoding_rs::{Encoding, BIG5, EUC_JP, EUC_KR, GBK, SHIFT_JIS, WINDOWS_1252};

/// Remove espaços nas pontas, NULs, BOM e caracteres de controle. Vazio vira `None`.
pub fn sanitize(input: &str) -> Option<String> {
    let cleaned: String = input
        .chars()
        .filter(|c| !c.is_control() && *c != '\u{FEFF}')
        .collect();
    let trimmed = cleaned.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// Encodings legados aceitos **somente quando declarados pela origem**.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // usado pelas integrações de nível 2/3 que entregam bytes (ainda não existem)
pub enum Declared {
    Utf8,
    ShiftJis,
    EucJp,
    EucKr,
    Gbk,
    Big5,
    Windows1252,
}

impl Declared {
    #[allow(dead_code)]
    fn encoding(self) -> &'static Encoding {
        match self {
            Self::Utf8 => encoding_rs::UTF_8,
            Self::ShiftJis => SHIFT_JIS,
            Self::EucJp => EUC_JP,
            Self::EucKr => EUC_KR,
            Self::Gbk => GBK,
            Self::Big5 => BIG5,
            Self::Windows1252 => WINDOWS_1252,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum DecodeError {
    /// Sem encoding declarado e os bytes não são UTF-8 válido: não se adivinha.
    UndeclaredInvalid,
    /// Os bytes não são válidos no encoding declarado.
    InvalidForDeclared,
}

/// Converte bytes recebidos de uma origem para UTF-8.
///
/// - BOM UTF-8/UTF-16 é reconhecido e removido.
/// - Sem declaração: só aceita UTF-8 válido.
/// - Com declaração: decodifica estritamente nesse encoding (qualquer byte
///   inválido é erro, não substituição).
#[allow(dead_code)]
pub fn decode_bytes(bytes: &[u8], declared: Option<Declared>) -> Result<String, DecodeError> {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        // O BOM é evidência explícita de UTF-8 e prevalece sobre uma declaração diferente.
        return decode_bytes(rest, Some(Declared::Utf8));
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return decode_utf16(rest, u16::from_le_bytes);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return decode_utf16(rest, u16::from_be_bytes);
    }
    match declared {
        None | Some(Declared::Utf8) => {
            std::str::from_utf8(bytes).map(str::to_owned).map_err(|_| DecodeError::UndeclaredInvalid)
        }
        Some(enc) => {
            let (text, _, had_errors) = enc.encoding().decode(bytes);
            if had_errors {
                Err(DecodeError::InvalidForDeclared)
            } else {
                Ok(text.into_owned())
            }
        }
    }
}

#[allow(dead_code)]
fn decode_utf16(bytes: &[u8], read: fn([u8; 2]) -> u16) -> Result<String, DecodeError> {
    if !bytes.len().is_multiple_of(2) {
        return Err(DecodeError::InvalidForDeclared);
    }
    let units: Vec<u16> = bytes.chunks_exact(2).map(|c| read([c[0], c[1]])).collect();
    String::from_utf16(&units).map_err(|_| DecodeError::InvalidForDeclared)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextIssue {
    /// Contém U+FFFD: a origem já perdeu bytes ao decodificar.
    ReplacementChar,
    /// Parece UTF-8 lido como Windows-1252/Latin-1 (ex.: "Ã©" em vez de "é").
    SuspectedMojibake,
}

impl TextIssue {
    fn as_str(self) -> &'static str {
        match self {
            Self::ReplacementChar => "contains replacement characters (U+FFFD)",
            Self::SuspectedMojibake => "looks like UTF-8 text decoded as Windows-1252/Latin-1",
        }
    }
}

/// Avalia (sem alterar) se o texto indica problema de codificação **na origem**.
pub fn assess(text: &str) -> Option<TextIssue> {
    if text.contains('\u{FFFD}') {
        return Some(TextIssue::ReplacementChar);
    }
    // Só vale a pena olhar se há caracteres típicos de dupla codificação.
    if !text.chars().any(|c| matches!(c, 'Ã' | 'Â' | 'â' | 'ã' | 'Ð' | 'Ñ' | 'ï' | 'Å') ) {
        return None;
    }
    let (bytes, _, had_errors) = WINDOWS_1252.encode(text);
    if had_errors || bytes.is_ascii() {
        return None;
    }
    // Reinterpretar como UTF-8 precisa dar texto válido COM sequências multibyte.
    match std::str::from_utf8(&bytes) {
        Ok(fixed) if fixed != text && !fixed.is_ascii() && fixed.chars().count() < text.chars().count() => {
            Some(TextIssue::SuspectedMojibake)
        }
        _ => None,
    }
}

/// Registra no diagnóstico (uma vez por player e tipo de problema, sem o conteúdo).
pub fn note_issue(player: &str, issue: TextIssue) {
    static SEEN: OnceLock<Mutex<HashSet<(String, TextIssue)>>> = OnceLock::new();
    let seen = SEEN.get_or_init(Default::default);
    let first = seen.lock().unwrap_or_else(|p| p.into_inner()).insert((player.to_owned(), issue));
    if first {
        log::warn!("{player}: metadata text {}", issue.as_str());
        crate::diagnostics::record(format!(
            "{player}: metadata text {} — the problem is in the player/plugin output, Ornidget does not alter it",
            issue.as_str()
        ));
    }
}

/// Avalia vários campos de uma faixa e registra o diagnóstico, se houver problema.
pub fn check_fields<'a>(player: &str, fields: impl IntoIterator<Item = Option<&'a str>>) {
    for text in fields.into_iter().flatten() {
        if let Some(issue) = assess(text) {
            note_issue(player, issue);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_only_removes_non_text() {
        assert_eq!(sanitize("  Olá, mundo \0\0").as_deref(), Some("Olá, mundo"));
        assert_eq!(sanitize("\u{FEFF}日本語のタイトル").as_deref(), Some("日本語のタイトル"));
        assert_eq!(sanitize("한국어 제목").as_deref(), Some("한국어 제목"));
        assert_eq!(sanitize("中文标题 — Café ñ").as_deref(), Some("中文标题 — Café ñ"));
        assert_eq!(sanitize("   "), None);
        assert_eq!(sanitize("\0"), None);
        assert_eq!(sanitize(""), None);
    }

    #[test]
    fn valid_utf8_is_never_reconverted() {
        for s in ["São Paulo", "日本語", "한국어", "中文", "Ñandú — ação"] {
            assert_eq!(decode_bytes(s.as_bytes(), None).as_deref(), Ok(s));
            assert_eq!(decode_bytes(s.as_bytes(), Some(Declared::Utf8)).as_deref(), Ok(s));
        }
        // Mesmo que alguém declare Shift-JIS errado, UTF-8 com BOM é reconhecido.
        let mut with_bom = vec![0xEF, 0xBB, 0xBF];
        with_bom.extend("日本語".as_bytes());
        assert_eq!(decode_bytes(&with_bom, Some(Declared::ShiftJis)).as_deref(), Ok("日本語"));
    }

    #[test]
    fn declared_legacy_encodings_decode_correctly() {
        let (sjis, _, _) = SHIFT_JIS.encode("日本語のタイトル");
        assert_eq!(decode_bytes(&sjis, Some(Declared::ShiftJis)).as_deref(), Ok("日本語のタイトル"));
        let (euckr, _, _) = EUC_KR.encode("한국어 제목");
        assert_eq!(decode_bytes(&euckr, Some(Declared::EucKr)).as_deref(), Ok("한국어 제목"));
        let (gbk, _, _) = GBK.encode("中文标题");
        assert_eq!(decode_bytes(&gbk, Some(Declared::Gbk)).as_deref(), Ok("中文标题"));
        let (w1252, _, _) = WINDOWS_1252.encode("Café — ação");
        assert_eq!(decode_bytes(&w1252, Some(Declared::Windows1252)).as_deref(), Ok("Café — ação"));
    }

    #[test]
    fn undeclared_invalid_bytes_are_not_guessed() {
        let (sjis, _, _) = SHIFT_JIS.encode("日本語のタイトル");
        // Sem declaração, bytes Shift-JIS NÃO viram japonês "por tentativa".
        assert_eq!(decode_bytes(&sjis, None), Err(DecodeError::UndeclaredInvalid));
        // Declarar o encoding errado também é erro, não texto trocado.
        assert_eq!(decode_bytes(&[0xFF, 0xFF, 0xFF], Some(Declared::ShiftJis)), Err(DecodeError::InvalidForDeclared));
        assert_eq!(decode_bytes(&[], None).as_deref(), Ok(""));
    }

    #[test]
    fn utf16_boms_are_understood() {
        let le: Vec<u8> = [0xFF, 0xFE].into_iter().chain("日本".encode_utf16().flat_map(|u| u.to_le_bytes())).collect();
        let be: Vec<u8> = [0xFE, 0xFF].into_iter().chain("日本".encode_utf16().flat_map(|u| u.to_be_bytes())).collect();
        assert_eq!(decode_bytes(&le, None).as_deref(), Ok("日本"));
        assert_eq!(decode_bytes(&be, None).as_deref(), Ok("日本"));
        assert!(decode_bytes(&[0xFF, 0xFE, 0x00], None).is_err());
    }

    #[test]
    fn assess_flags_suspicious_text_without_touching_it() {
        assert_eq!(assess("Caf\u{FFFD}"), Some(TextIssue::ReplacementChar));
        // "São Paulo" lido como Latin-1: "SÃ£o Paulo"
        assert_eq!(assess("SÃ£o Paulo"), Some(TextIssue::SuspectedMojibake));
        // "é" duplamente codificado
        assert_eq!(assess("CafÃ©"), Some(TextIssue::SuspectedMojibake));
        // Texto legítimo, mesmo com acentos ou CJK, não é marcado.
        for ok in ["São Paulo", "Café", "日本語", "한국어", "Ãngela", "Ñandú", "Ça va", "plain ascii"] {
            assert_eq!(assess(ok), None, "{ok}");
        }
    }
}
