# Segurança do endpoint

- Escuta só em `127.0.0.1` (não é exposto na rede local; acesso LAN com token ainda não existe).
- **Host**: precisa ser `127.0.0.1`, `localhost` ou `[::1]` com a porta certa (contra DNS rebinding).
- **Origin** (navegadores): aceitos `localhost`/`127.0.0.1`, `null` (arquivo local), as origens **oficiais do overlay** e as que o usuário cadastrar. Qualquer outra recebe `403`. Requisições sem `Origin` (OBS por URL local, curl) passam: CORS não é autenticação.
- **Origens oficiais** ficam numa lista interna (`OFFICIAL_OVERLAY_ORIGINS` em `src-tauri/src/server/security.rs`), fora das configurações do usuário. Hoje: `https://music-widget.netlify.app` (esquema + domínio + porta **exatos**, sem curingas; subdomínios e previews do Netlify **não** são aceitos). Para migrar para `ornidget.com.br`, acrescente a nova origem quando o domínio estiver publicado e validado.
- Capas de arquivos locais (MPRIS) só são entregues se os bytes forem de uma imagem real, ≤ 8 MB; o caminho nunca é exposto.
- O endpoint `/api/v1/status` só traz um **resumo** da compatibilidade (sem caminhos de arquivo).
- O diagnóstico exportado não contém título, artista, álbum, histórico, tokens nem o nome de usuário nos caminhos.
- Limites: 64 requisições simultâneas, 32 clientes Socket.IO, payload de cliente ≤ 4 KB. Sem timeout de leitura de cabeçalhos (risco baixo, só loopback).
