//! Privacidade na exportação: tudo que sai do app para diagnóstico (cópia para
//! suporte, `/api/v1/status`, lista de erros recentes) passa por aqui.
//!
//! Princípio: **nunca exportar diretórios**. Em vez de "mascarar parte" de um
//! caminho, exporta-se só o nome do arquivo e uma categoria de local
//! (`user_profile`, `program_files`, `system`, `other`). Assim, mesmo que a
//! detecção da pasta pessoal falhe (maiúsculas/minúsculas, `\\?\`, separadores
//! mistos, outro usuário), nenhum segmento de pasta pessoal é exportado.
//!
//! Estas funções são puras e independentes do sistema operacional em que rodam:
//! tratam caminhos Windows e Unix em qualquer host. Os caminhos usados
//! internamente pelos adaptadores e pela descoberta **não** são alterados.

use serde_json::{json, Value};

/// Valor usado quando não é possível sanitizar com segurança.
pub const REDACTED: &str = "[redacted]";

/// Categorias de local do executável (nunca o caminho).
#[cfg_attr(not(test), allow(dead_code))]
pub const LOCATIONS: &[&str] = &["user_profile", "program_files", "system", "other"];

/// `/` e `\` tratados igualmente; remove o prefixo verbatim do Windows (`\\?\`).
fn normalize(path: &str) -> String {
    let p = path.trim().replace('\\', "/");
    let p = p.strip_prefix("//?/").or_else(|| p.strip_prefix("//./")).unwrap_or(&p);
    p.to_owned()
}

fn segments(normalized: &str) -> Vec<&str> {
    normalized.split('/').filter(|s| !s.is_empty()).collect()
}

/// `C:` sozinho (raiz de unidade) não é um nome de arquivo.
fn is_drive(s: &str) -> bool {
    s.len() == 2 && s.as_bytes()[1] == b':' && s.as_bytes()[0].is_ascii_alphabetic()
}

fn has_control(s: &str) -> bool {
    s.chars().any(char::is_control)
}

/// Classifica **sem exportar** o local de um caminho.
pub fn classify_location(path: &str, home: Option<&str>) -> &'static str {
    let n = normalize(path).to_lowercase();
    // Pasta pessoal conhecida (comparação sem diferenciar maiúsculas, `\` = `/`).
    if let Some(home) = home.map(|h| normalize(h).to_lowercase()).filter(|h| h.len() > 3) {
        let home = home.trim_end_matches('/');
        if n == home || n.starts_with(&format!("{home}/")) {
            return "user_profile";
        }
    }
    // Pastas pessoais em geral (inclui as de outros usuários da máquina).
    let user_profile_prefixes = ["/users/", "/home/", "/var/home/", "/root/", "/run/user/", "/mnt/c/users/"];
    let starts_user = n.starts_with('~')
        || user_profile_prefixes.iter().any(|p| n.starts_with(p))
        || (n.len() > 3 && n.as_bytes()[1] == b':' && n[2..].starts_with("/users/"));
    if starts_user {
        return "user_profile";
    }
    let drive_stripped = if n.len() > 2 && n.as_bytes()[1] == b':' { &n[2..] } else { n.as_str() };
    if drive_stripped.starts_with("/program files/")
        || drive_stripped.starts_with("/program files (x86)/")
        || drive_stripped.starts_with("/programdata/")
        || drive_stripped.starts_with("/opt/")
        || drive_stripped.starts_with("/applications/")
        || drive_stripped.starts_with("/usr/local/")
    {
        return "program_files";
    }
    if drive_stripped.starts_with("/windows/")
        || ["/usr/", "/bin/", "/sbin/", "/lib/", "/lib64/", "/snap/", "/nix/store/", "/var/lib/flatpak/", "/var/lib/snapd/", "/system/"]
            .iter()
            .any(|p| drive_stripped.starts_with(p))
    {
        return "system";
    }
    "other"
}

/// Executável para exportação: só o nome do arquivo e a categoria do local.
/// Se não houver um nome utilizável, `name` é `"[redacted]"`.
pub fn export_exe(path: &str, home: Option<&str>) -> Value {
    let n = normalize(path);
    let name = segments(&n).last().copied().filter(|s| !has_control(s) && s.len() <= 128 && *s != ".." && !is_drive(s));
    json!({
        "name": name.unwrap_or(REDACTED),
        "location": if name.is_some() { classify_location(path, home) } else { "other" },
    })
}

/// Identificadores de aplicativo às vezes são caminhos completos (AUMID de apps
/// sem pacote). Se parece um caminho, exporta só o nome do arquivo.
pub fn export_app_id(id: &str) -> String {
    if id.contains('/') || id.contains('\\') {
        let n = normalize(id);
        match segments(&n).last() {
            Some(last) if !has_control(last) && !is_drive(last) => (*last).to_owned(),
            _ => REDACTED.to_owned(),
        }
    } else {
        id.to_owned()
    }
}

/// Remove caminhos pessoais de textos livres (mensagens de erro).
/// Cada "palavra" que contenha uma pasta pessoal vira `[redacted-path]`.
pub fn scrub_text(input: &str, home: Option<&str>) -> String {
    let home_n = home.map(|h| normalize(h).to_lowercase()).filter(|h| h.len() > 3);
    let is_delim = |c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | ',' | ';' | '=' | '`');
    let mut out = String::with_capacity(input.len());
    let mut token = String::new();
    let flush = |token: &mut String, out: &mut String| {
        if token.is_empty() {
            return;
        }
        let trailing: String = token.chars().rev().take_while(|c| matches!(c, ':' | '.' | '!' | '?')).collect::<Vec<_>>().into_iter().rev().collect();
        let core = &token[..token.len() - trailing.len()];
        let n = normalize(core).to_lowercase();
        let personal = n.starts_with('~')
            || ["/users/", "/home/", "/var/home/", "/run/user/", "/root/"].iter().any(|m| n.contains(m))
            || home_n.as_deref().is_some_and(|h| n.contains(h.trim_end_matches('/')));
        if personal {
            out.push_str("[redacted-path]");
            out.push_str(&trailing);
        } else {
            out.push_str(token);
        }
        token.clear();
    };
    for c in input.chars() {
        if is_delim(c) {
            flush(&mut token, &mut out);
            out.push(c);
        } else {
            token.push(c);
        }
    }
    flush(&mut token, &mut out);
    out
}

#[cfg(test)]
mod tests;
