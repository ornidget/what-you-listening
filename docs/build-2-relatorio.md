# Relatório — Build 2 (endpoint + detecção no Windows)

## Implementado
- Overlay Server (Axum) em `127.0.0.1:1997`: `/`, `/api/v1/health`,
  `/api/v1/state`, `/api/v1/status`, `/covers/current`, `/ws`.
- WebSocket com estado inicial, eventos por mudança (sem flood: avanço normal
  da posição não gera evento), heartbeat, limite de clientes, isolamento de
  clientes lentos e fechamento controlado ao reiniciar.
- Segurança: validação de Host (DNS rebinding), Origin com lista de sites
  autorizados, preflight com Private Network Access, limite de requisições.
- Media State Manager com detecção de troca de faixa, pausa/retomada e seek.
- Adaptador GSMTC: thread dedicada, eventos nativos (sessões, sessão atual,
  metadados, reprodução, linha do tempo) com releitura leve a cada 2 s/5 s,
  capa lida só quando a faixa muda, tipo confirmado pelos bytes, limite de 8 MB.
- Porta configurável com reinício controlado; erro de porta ocupada ou
  reservada exibido na interface.
- Bandeja (abrir, estado da fonte, estado do endpoint, sair), fechar oculta a
  janela, instância única, encerramento libera a porta.
- Telas Now Playing (capa com troca suave, progresso interpolado, equalizador
  só tocando), Endpoint, Settings e About; tokens de cor da seção 14.
- `CREDITS.md`, `docs/api.md`, logs com rotação.

## Verificado
Linux (Ubuntu 24.04, Xvfb + Openbox, Rust 1.91.1):
- `cargo test`: 20 testes, incluindo servidor real em socket TCP (health,
  state, status, capa com ETag/304, Host/Origin/CORS/PNA, WebSocket com estado
  inicial e eventos, conflito de porta e liberação da porta ao parar).
- `cargo clippy` sem avisos; `npm run build` sem erros.
- App rodando: endpoint responde; `Host` falso recebe 403; WebSocket recebe o
  estado; contador de clientes atualiza na tela; segunda execução sai e foca a
  primeira; fechar a janela a oculta e o endpoint segue respondendo (também com
  a janela X destruída à força); troca de porta pela tela move o servidor de
  1997 para 2001; ao encerrar, a porta é liberada.

Windows:
- O código GSMTC passou em `cargo check` e `cargo clippy` para o alvo
  `x86_64-pc-windows-msvc` (tipos e chamadas WinRT conferidos).
- **Não executado no Windows.** A detecção real, os testes unitários
  exclusivos do Windows (nomes de players, capa, datas) e a bandeja precisam
  ser validados aí.

## Não verificado / limitações conhecidas
- "Sair completamente" pela bandeja: não testado (o Xvfb não tem área de
  notificação); o encerramento por sinal libera a porta.
- O GSMTC entrega um único texto de artista; ele não é dividido.
- Navegadores podem publicar mídia sem duração; nesse caso a posição é `null`.
- O servidor HTTP não tem timeout de leitura de cabeçalhos (risco baixo por
  ouvir só em loopback).
- Interface ainda só em português; i18n (6 idiomas) é uma build futura.

## Próximas builds sugeridas
1. Validação no Windows e ajustes do GSMTC com players reais.
2. Barra de título personalizada + inicialização com o sistema.
3. Adaptador Linux (MPRIS).
4. Internacionalização.
5. Histórico SQLite. 6. Fontes remotas. 7. Acesso LAN com token.
